//! The `webhook-server` config file's settings.

use std::sync::Arc;

use laravel::config::Section;

use crate::{BackoffStrategy, DefaultSigner, ExponentialBackoffStrategy, Signer};

/// The settings of `config/webhook-server.php`. [`WebhookCall::create`](crate::WebhookCall::create)
/// starts every call from them.
///
/// ```ignore
/// Application::configure()
///     .with_config(|config, _| {
///         let webhooks = config.section_mut::<WebhookServerConfig>();
///         webhooks.tries = 5;
///         webhooks.queue = "webhooks".to_owned();
///     })
/// ```
#[derive(Debug, Clone, Section)]
pub struct WebhookServerConfig {
    /// The default queue that should be used to send webhook requests. `queue`.
    #[section(default = "default")]
    pub queue: String,

    /// The default queue connection that should be used to send webhook requests, or `None` for
    /// the default connection. `connection`.
    pub connection: Option<String>,

    /// The default HTTP verb to use. `http_verb`.
    #[section(default = "post")]
    pub http_verb: String,

    /// The proxy to send requests through, such as `http://proxy:8080`. `proxy`.
    pub proxy: Option<String>,

    /// Calculates the signature that will be added to the headers of the webhook request.
    /// `signer`.
    #[section(default = Arc::new(DefaultSigner::default()))]
    pub signer: Arc<dyn Signer>,

    /// The name of the header where the signature will be added. `signature_header_name`.
    #[section(default = "Signature")]
    pub signature_header_name: String,

    /// The name of the header where the timestamp will be added. `timestamp_header_name`.
    #[section(default = "Timestamp")]
    pub timestamp_header_name: String,

    /// Send the webhook UUID in this header, or `None` to not send it. `webhook_id_header_name`.
    #[section(default = "Webhook-Id")]
    pub webhook_id_header_name: Option<String>,

    /// The headers that will be added to all webhook requests. `headers`.
    #[section(default = vec![("Content-Type".to_owned(), "application/json".to_owned())])]
    pub headers: Vec<(String, String)>,

    /// If a call to a webhook takes longer than this amount of seconds, the attempt is
    /// considered failed. `timeout_in_seconds`.
    #[section(default = 3)]
    pub timeout_in_seconds: u64,

    /// The amount of times the webhook should be called before we give up. `tries`.
    #[section(default = 3)]
    pub tries: u32,

    /// Determines how many seconds there should be between attempts. `backoff_strategy`.
    #[section(default = Arc::new(ExponentialBackoffStrategy))]
    pub backoff_strategy: Arc<dyn BackoffStrategy>,

    /// Retry only these HTTP statuses, or `None` to retry every unsuccessful status. Connection
    /// failures are still retried. `retryable_status_codes`.
    pub retryable_status_codes: Option<Vec<u16>>,

    /// Use the response's `Retry-After` header as a minimum retry delay. `respect_retry_after`.
    #[section(default = false)]
    pub respect_retry_after: bool,

    /// Randomize the backoff delay between zero and the strategy's delay. `retry_with_jitter`.
    #[section(default = false)]
    pub retry_with_jitter: bool,

    /// Verify the SSL certificate of the webhook's destination. `verify_ssl`.
    #[section(default = true)]
    pub verify_ssl: bool,

    /// Fail the queued job when the last attempt fails, instead of deleting it.
    /// `throw_exception_on_failure`.
    #[section(default = false)]
    pub throw_exception_on_failure: bool,

    /// The tags of the job that performs the webhook request. `tags`.
    #[section(default = Vec::new())]
    pub tags: Vec<String>,
}
