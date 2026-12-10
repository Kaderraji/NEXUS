//! Bounded subprocess execution for the Chromium runtime.
//!
//! Everything NEXUS runs is argument-based: no shell, no string interpolation,
//! and a hard deadline. A browser executable or an X11 query tool that hangs
//! must not hang NEXUS, and a tool that writes a lot to one pipe must not
//! deadlock the other one.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Default deadline for a short tool invocation (version query, window query).
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(3);

/// What a finished tool produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

impl ToolOutput {
    pub fn success(&self) -> bool {
        self.status.success()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("cannot start '{tool}': {source}")]
    Spawn {
        tool: String,
        #[source]
        source: std::io::Error,
    },

    #[error("'{tool}' did not finish within {} ms", timeout.as_millis())]
    Timeout { tool: String, timeout: Duration },
}

/// Spawns the tool, retrying `ETXTBSY` briefly.
///
/// `ETXTBSY` means the file is still open for writing somewhere in the process
/// tree — after an update, or when a test has just written the script it is
/// about to run. It clears on its own within milliseconds; anything else is
/// reported immediately.
fn spawn(tool: &Path, args: &[OsString]) -> std::io::Result<std::process::Child> {
    const ETXTBSY: i32 = 26;
    let mut attempts = 0;
    loop {
        let result = Command::new(tool)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match result {
            Err(error) if error.raw_os_error() == Some(ETXTBSY) && attempts < 10 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

/// Runs `tool` with `args` and waits at most `timeout`.
///
/// The child gets no stdin, and both output pipes are drained by reader
/// threads, so a chatty or waiting child cannot block the caller. On timeout
/// the child is killed and reaped before the error is returned.
pub fn run(tool: &Path, args: &[OsString], timeout: Duration) -> Result<ToolOutput, ToolError> {
    let name = tool.display().to_string();
    let mut child = spawn(tool, args).map_err(|source| ToolError::Spawn {
        tool: name.clone(),
        source,
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let readers = [
        stdout.map(|mut pipe| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        }),
        stderr.map(|mut pipe| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        }),
    ];

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(source) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ToolError::Spawn {
                    tool: name.clone(),
                    source,
                });
            }
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };

    // After the child exited (or was killed) both pipes reach EOF, so the
    // readers finish promptly.
    let mut drained = Vec::with_capacity(2);
    for reader in readers.into_iter().flatten() {
        drained.push(reader.join().unwrap_or_default());
    }
    let stdout = drained.first().cloned().unwrap_or_default();
    let stderr = drained.get(1).cloned().unwrap_or_default();

    match status {
        Some(status) => Ok(ToolOutput {
            status,
            stdout,
            stderr,
        }),
        None => Err(ToolError::Timeout {
            tool: name,
            timeout,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_command_reports_its_output() {
        let output = run(
            Path::new("/bin/sh"),
            &[OsString::from("-c"), OsString::from("printf 'hello'")],
            TOOL_TIMEOUT,
        )
        .unwrap();
        assert!(output.success());
        assert_eq!(output.stdout, "hello");
    }

    #[test]
    fn a_missing_tool_is_a_spawn_error() {
        let error = run(
            Path::new("/nonexistent/nexus-tool"),
            &[],
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(matches!(error, ToolError::Spawn { .. }));
    }

    #[test]
    fn a_hanging_tool_is_killed_at_the_deadline() {
        let error = run(
            Path::new("/bin/sh"),
            &[OsString::from("-c"), OsString::from("sleep 5")],
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(matches!(error, ToolError::Timeout { .. }));
    }
}
