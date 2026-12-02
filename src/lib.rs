//! Send signed webhooks from Laravel Rust: a port of
//! [spatie/laravel-webhook-server](https://github.com/spatie/laravel-webhook-server) 4.0.0. See the
//! [README](https://github.com/rivervo/laravel-webhook-server) for the guide.
//!
//! [`WebhookCall`] builds a call, signs its JSON body with HMAC-SHA256, and queues a
//! [`CallWebhookJob`] that sends it and retries it with a backoff strategy.

mod backoff;
mod call;
mod config;
pub mod errors;
pub mod events;
mod job;
mod provider;
mod signer;

pub use crate::backoff::{BackoffStrategy, ExponentialBackoffStrategy};
pub use crate::call::WebhookCall;
pub use crate::config::WebhookServerConfig;
pub use crate::errors::{CouldNotCallWebhook, WebhookCallFailed};
pub use crate::events::{
    DispatchingWebhookCallEvent, FinalWebhookCallFailedEvent, WebhookCallFailedEvent, WebhookCallSucceededEvent,
};
pub use crate::job::{CallWebhookJob, OutputType};
pub use crate::provider::WebhookServerServiceProvider;
pub use crate::signer::{DefaultSigner, Signer};
