use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("API returned {status}: {body}")]
    Api { status: u16, body: String },
    #[error("not signed in")]
    NotSignedIn,
    #[error("unexpected response: {0}")]
    Decode(String),
    #[error("hub error: {0}")]
    Hub(String),
    #[error("{0}")]
    Local(String),
}

impl From<reqwest::Error> for Error {
    fn from(value: reqwest::Error) -> Self {
        let value = value.without_url();
        let mut detail = value.to_string();
        let mut source = std::error::Error::source(&value);
        while let Some(cause) = source {
            detail.push_str(": ");
            detail.push_str(&cause.to_string());
            source = cause.source();
        }
        Self::Network(detail)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Self::Decode(value.to_string())
    }
}

impl From<tokio_tungstenite::tungstenite::Error> for Error {
    fn from(value: tokio_tungstenite::tungstenite::Error) -> Self {
        Self::Hub(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reqwest_errors_strip_sensitive_urls() {
        let error = reqwest::Client::new()
            .get("ftp://example.invalid/secret-token?key=abc")
            .send()
            .await
            .unwrap_err();
        let error = Error::from(error);
        let display = error.to_string();
        assert!(!display.contains("secret-token"), "{display}");
        assert!(!display.contains("example.invalid"), "{display}");
    }
}
