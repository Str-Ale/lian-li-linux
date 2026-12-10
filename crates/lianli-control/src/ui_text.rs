use lianli_shared::ui_message::{UiError, UiMessage, UiText};
use std::fmt;

pub fn text(key: &str, english: &str) -> UiText {
    UiText::new(UiMessage::new(key), english)
}

pub fn keyed(key: &str, english: impl Into<String>) -> UiError {
    UiError::new(UiMessage::new(key), english)
}

pub(crate) fn bounded(message: UiText) -> (String, Option<UiMessage>) {
    let message = message.truncated(2048);
    (message.english, message.ui)
}

/// A failure that world-readable switch progress may show. Its public text must
/// name no paths or user-authored names. It displays as the detailed English
/// that logs and the CLI receive.
#[derive(Debug)]
pub(crate) struct PublicFailure {
    public: UiText,
    detail: String,
}

impl PublicFailure {
    pub(crate) fn new(public: UiText, detail: impl Into<String>) -> Self {
        Self {
            public,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for PublicFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for PublicFailure {}

/// The public text of an error whose outermost layer is a [`PublicFailure`].
/// A layer wrapped around it, such as a rollback outcome, must not be hidden.
pub(crate) fn public_failure(error: &anyhow::Error) -> Option<UiText> {
    error
        .downcast_ref::<PublicFailure>()
        .filter(|failure| failure.to_string() == error.to_string())
        .map(|failure| failure.public.clone())
}
