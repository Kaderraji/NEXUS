use std::process::ExitCode;

fn main() -> ExitCode {
    match nexus::run() {
        Ok(code) => {
            if code == glib::ExitCode::SUCCESS {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            // The logger may not be initialised yet, so this always goes to stderr.
            eprintln!("nexus: fatal: {error}");
            ExitCode::FAILURE
        }
    }
}
