//! Application metadata and its validation rules.
//!
//! In Phase 1 the browser engine is a stored preference only: nothing in this
//! crate launches WebKitGTK, Chrome or Brave.

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

pub const MAX_NAME_LEN: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BrowserEngine {
    WebKit,
    Chromium,
    Auto,
}

impl BrowserEngine {
    pub const ALL: [BrowserEngine; 3] = [
        BrowserEngine::Auto,
        BrowserEngine::WebKit,
        BrowserEngine::Chromium,
    ];

    /// Wire/database representation. Must match the `CHECK` constraints in
    /// `data/migrations/001_initial.sql`.
    pub fn as_str(self) -> &'static str {
        match self {
            BrowserEngine::WebKit => "webkit",
            BrowserEngine::Chromium => "chromium",
            BrowserEngine::Auto => "auto",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BrowserEngine::WebKit => "WebKitGTK",
            BrowserEngine::Chromium => "Chromium family",
            BrowserEngine::Auto => "Automatic (not decided)",
        }
    }

    pub fn parse(value: &str) -> Result<Self, ValidationError> {
        match value {
            "webkit" => Ok(BrowserEngine::WebKit),
            "chromium" => Ok(BrowserEngine::Chromium),
            "auto" => Ok(BrowserEngine::Auto),
            other => Err(ValidationError::UnknownEngine(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidationError {
    #[error("name must not be empty")]
    EmptyName,

    #[error("name must be at most {MAX_NAME_LEN} characters")]
    NameTooLong,

    #[error("url must be an absolute http or https URL")]
    InvalidUrl,

    #[error("unsupported URL scheme: {0}")]
    UnsupportedScheme(String),

    #[error("unknown browser engine: {0}")]
    UnknownEngine(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub engine: BrowserEngine,
    pub profile_id: Uuid,
    pub background_enabled: bool,
    pub keep_alive: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl AppConfig {
    /// Builds a validated application record. The URL is normalised by `url`.
    pub fn new(
        name: &str,
        url: &str,
        engine: BrowserEngine,
        profile_id: Uuid,
    ) -> Result<Self, ValidationError> {
        let (name, url) = validate_name_and_url(name, url)?;
        let now = timestamp_now();
        Ok(Self {
            id: Uuid::new_v4(),
            name,
            url,
            engine,
            profile_id,
            background_enabled: false,
            keep_alive: false,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// Re-validates user-editable fields. Used on every update so an invalid
    /// record can never be persisted.
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_name_and_url(&self.name, &self.url).map(|_| ())
    }

    pub fn normalized(mut self) -> Result<Self, ValidationError> {
        let (name, url) = validate_name_and_url(&self.name, &self.url)?;
        self.name = name;
        self.url = url;
        Ok(self)
    }
}

pub fn timestamp_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn validate_name_and_url(name: &str, url: &str) -> Result<(String, String), ValidationError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ValidationError::EmptyName);
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(ValidationError::NameTooLong);
    }
    Ok((name.to_string(), validate_web_url(url)?.to_string()))
}

/// Parses an address the runtime is willing to load.
///
/// Only absolute `http`/`https` URLs with a host are accepted. This is the same
/// rule the registry applies to stored applications, reused at every navigation
/// boundary so a page cannot steer the window to `file:` or a custom scheme.
pub fn validate_web_url(url: &str) -> Result<Url, ValidationError> {
    let parsed = Url::parse(url.trim()).map_err(|_| ValidationError::InvalidUrl)?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(ValidationError::UnsupportedScheme(other.to_string())),
    }
    if parsed.host_str().is_none() {
        return Err(ValidationError::InvalidUrl);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https() {
        assert!(AppConfig::new(
            "Mail",
            "https://mail.google.com/",
            BrowserEngine::Auto,
            Uuid::new_v4()
        )
        .is_ok());
        assert!(AppConfig::new(
            "Local",
            "http://localhost:8080",
            BrowserEngine::Auto,
            Uuid::new_v4()
        )
        .is_ok());
    }

    #[test]
    fn rejects_other_schemes_and_relative_urls() {
        let profile = Uuid::new_v4();
        assert_eq!(
            AppConfig::new("Bad", "ftp://example.com", BrowserEngine::Auto, profile),
            Err(ValidationError::UnsupportedScheme("ftp".into()))
        );
        assert_eq!(
            AppConfig::new("Bad", "example.com", BrowserEngine::Auto, profile),
            Err(ValidationError::InvalidUrl)
        );
    }

    #[test]
    fn rejects_empty_name_and_trims() {
        let profile = Uuid::new_v4();
        assert_eq!(
            AppConfig::new("   ", "https://example.com", BrowserEngine::Auto, profile),
            Err(ValidationError::EmptyName)
        );
        let app = AppConfig::new(
            "  Chat  ",
            "https://example.com",
            BrowserEngine::Auto,
            profile,
        )
        .unwrap();
        assert_eq!(app.name, "Chat");
    }

    #[test]
    fn engine_strings_round_trip() {
        for engine in BrowserEngine::ALL {
            assert_eq!(BrowserEngine::parse(engine.as_str()), Ok(engine));
        }
        assert!(matches!(
            BrowserEngine::parse("gecko"),
            Err(ValidationError::UnknownEngine(_))
        ));
    }
}
