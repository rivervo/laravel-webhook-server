//! The package's errors: `Spatie\WebhookServer\Exceptions`.

/// A webhook can't be dispatched: `CouldNotCallWebhook`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CouldNotCallWebhook {
    /// `urlNotSet`.
    #[error("Could not call the webhook because the url has not been set.")]
    UrlNotSet,
    /// `secretNotSet`.
    #[error("Could not call the webhook because no secret has been set.")]
    SecretNotSet,
}

impl CouldNotCallWebhook {
    /// `CouldNotCallWebhook::urlNotSet()`.
    pub const fn url_not_set() -> Self {
        Self::UrlNotSet
    }

    /// `CouldNotCallWebhook::secretNotSet()`.
    pub const fn secret_not_set() -> Self {
        Self::SecretNotSet
    }
}

/// The last attempt of a webhook call failed and `throw_exception_on_failure` is set: the
/// exception PHP's job fails with.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct WebhookCallFailed {
    /// The type of the error, such as `Status` or `Connection`.
    pub error_type: String,
    /// The error's message.
    pub message: String,
}
