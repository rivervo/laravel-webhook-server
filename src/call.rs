//! Building and dispatching a webhook call: `WebhookCall`.

use std::sync::Arc;

use laravel::queue::JobId;
use serde_json::Value;

use crate::errors::CouldNotCallWebhook;
use crate::events::DispatchingWebhookCallEvent;
use crate::job::{CallWebhookJob, OutputType, set_header};
use crate::{BackoffStrategy, Signer, WebhookServerConfig};

/// A webhook call to build and dispatch: `WebhookCall`.
///
/// ```ignore
/// WebhookCall::create()
///     .url("https://other-app.com/webhooks")
///     .payload(json!({ "key": "value" }))
///     .use_secret("sign-using-this-secret")
///     .dispatch()
///     .await?;
/// ```
#[derive(Debug, Clone)]
pub struct WebhookCall {
    call_webhook_job: CallWebhookJob,
    uuid: String,
    secret: Option<String>,
    signer: Arc<dyn Signer>,
    backoff_strategy: Arc<dyn BackoffStrategy>,
    headers: Vec<(String, String)>,
    webhook_id_header_name: Option<String>,
    sign_webhook: bool,
    queue: Option<String>,
    connection: Option<String>,
}

impl WebhookCall {
    /// A call with the `webhook-server` config's settings and a new UUID: `create()`.
    ///
    /// # Panics
    ///
    /// Panics outside a request, a command, a job, or an
    /// [`Application::scope`](laravel::Application::scope), since it reads the config.
    pub fn create() -> Self {
        let config = laravel::config().section::<WebhookServerConfig>().clone();

        let job = CallWebhookJob {
            webhook_url: None,
            http_verb: String::new(),
            proxy: None,
            tries: 1,
            retryable_status_codes: None,
            respect_retry_after: false,
            use_retry_jitter: false,
            request_timeout: 0,
            backoff: Vec::new(),
            headers: Vec::new(),
            verify_ssl: true,
            use_timestamp: false,
            throw_exception_on_failure: false,
            payload: Value::Array(Vec::new()),
            prepared_body: None,
            meta: Value::Array(Vec::new()),
            tags: Vec::new(),
            uuid: String::new(),
            output_type: OutputType::Json,
        };

        Self {
            call_webhook_job: job,
            uuid: String::new(),
            secret: None,
            signer: Arc::clone(&config.signer),
            backoff_strategy: Arc::clone(&config.backoff_strategy),
            headers: Vec::new(),
            webhook_id_header_name: None,
            sign_webhook: true,
            queue: None,
            connection: None,
        }
        .uuid(laravel::str::uuid().to_string())
        .on_queue(Some(config.queue))
        .on_connection(config.connection)
        .use_http_verb(config.http_verb)
        .maximum_tries(config.tries)
        .retry_on(config.retryable_status_codes)
        .respect_retry_after(config.respect_retry_after)
        .with_jitter(config.retry_with_jitter)
        .timeout_in_seconds(config.timeout_in_seconds)
        .with_headers(config.headers)
        .with_webhook_id_header(config.webhook_id_header_name)
        .with_tags(config.tags)
        .verify_ssl(config.verify_ssl)
        .throw_exception_on_failure(config.throw_exception_on_failure)
        .use_proxy(config.proxy)
    }

    /// `url`.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.call_webhook_job.webhook_url = Some(url.into());
        self
    }

    /// The payload, sent as JSON: `payload`.
    #[must_use]
    pub fn payload(mut self, payload: Value) -> Self {
        self.call_webhook_job.payload = payload;
        self.call_webhook_job.output_type = OutputType::Json;
        self
    }

    /// `uuid`.
    #[must_use]
    pub fn uuid(mut self, uuid: impl Into<String>) -> Self {
        self.uuid = uuid.into();
        self.call_webhook_job.uuid.clone_from(&self.uuid);
        self
    }

    /// `getUuid`.
    pub fn get_uuid(&self) -> &str {
        &self.uuid
    }

    /// `getUrl`.
    pub fn get_url(&self) -> Option<&str> {
        self.call_webhook_job.webhook_url.as_deref()
    }

    /// The queue the job joins, or `None` for the connection's default queue: `onQueue`.
    #[must_use]
    pub fn on_queue(mut self, queue: Option<String>) -> Self {
        self.queue = queue;
        self
    }

    /// The queue connection, or `None` for the default connection: `onConnection`.
    #[must_use]
    pub fn on_connection(mut self, connection: Option<String>) -> Self {
        self.connection = connection;
        self
    }

    /// The secret the call is signed with: `useSecret`.
    #[must_use]
    pub fn use_secret(mut self, secret: impl Into<String>) -> Self {
        self.secret = Some(secret.into());
        self
    }

    /// `useHttpVerb`.
    #[must_use]
    pub fn use_http_verb(mut self, verb: impl Into<String>) -> Self {
        self.call_webhook_job.http_verb = verb.into();
        self
    }

    /// `maximumTries`.
    #[must_use]
    pub fn maximum_tries(mut self, tries: u32) -> Self {
        self.call_webhook_job.tries = tries;
        self
    }

    /// Retry only these statuses, or every unsuccessful one with `None`: `retryOn`.
    #[must_use]
    pub fn retry_on(mut self, status_codes: Option<Vec<u16>>) -> Self {
        self.call_webhook_job.retryable_status_codes = status_codes;
        self
    }

    /// `respectRetryAfter`.
    #[must_use]
    pub fn respect_retry_after(mut self, respect: bool) -> Self {
        self.call_webhook_job.respect_retry_after = respect;
        self
    }

    /// `withJitter`.
    #[must_use]
    pub fn with_jitter(mut self, use_jitter: bool) -> Self {
        self.call_webhook_job.use_retry_jitter = use_jitter;
        self
    }

    /// `useBackoffStrategy`.
    #[must_use]
    pub fn use_backoff_strategy(mut self, strategy: impl BackoffStrategy) -> Self {
        self.backoff_strategy = Arc::new(strategy);
        self
    }

    /// `timeoutInSeconds`.
    #[must_use]
    pub fn timeout_in_seconds(mut self, timeout_in_seconds: u64) -> Self {
        self.call_webhook_job.request_timeout = timeout_in_seconds;
        self
    }

    /// `signUsing`.
    #[must_use]
    pub fn sign_using(mut self, signer: impl Signer) -> Self {
        self.signer = Arc::new(signer);
        self
    }

    /// Send the call without a signature, so no secret is needed: `doNotSign`.
    #[must_use]
    pub fn do_not_sign(mut self) -> Self {
        self.sign_webhook = false;
        self
    }

    /// Adds headers, replacing ones with the same name: `withHeaders`.
    #[must_use]
    pub fn with_headers<I, K, V>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (name, value) in headers {
            set_header(&mut self.headers, &name.into(), value.into());
        }
        self
    }

    /// The header the UUID is sent in, or `None` to not send it: `withWebhookIdHeader`.
    #[must_use]
    pub fn with_webhook_id_header(mut self, header_name: Option<String>) -> Self {
        self.webhook_id_header_name = header_name;
        self
    }

    /// `verifySsl`.
    #[must_use]
    pub fn verify_ssl(mut self, verify_ssl: bool) -> Self {
        self.call_webhook_job.verify_ssl = verify_ssl;
        self
    }

    /// `doNotVerifySsl`.
    #[must_use]
    pub fn do_not_verify_ssl(self) -> Self {
        self.verify_ssl(false)
    }

    /// `throwExceptionOnFailure`.
    #[must_use]
    pub fn throw_exception_on_failure(mut self, throw_exception_on_failure: bool) -> Self {
        self.call_webhook_job.throw_exception_on_failure = throw_exception_on_failure;
        self
    }

    /// Sends requests through this proxy, such as `http://proxy:8080`: `useProxy`.
    #[must_use]
    pub fn use_proxy(mut self, proxy: Option<String>) -> Self {
        self.call_webhook_job.proxy = proxy;
        self
    }

    /// Meta data passed to the events, not sent: `meta`.
    #[must_use]
    pub fn meta(mut self, meta: Value) -> Self {
        self.call_webhook_job.meta = meta;
        self
    }

    /// `withTags`.
    #[must_use]
    pub fn with_tags<I, S>(mut self, tags: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.call_webhook_job.tags = tags.into_iter().map(Into::into).collect();
        self
    }

    /// Adds the `Timestamp` header with the time of each attempt: `useTimestamp`.
    #[must_use]
    pub fn use_timestamp(mut self, use_timestamp: bool) -> Self {
        self.call_webhook_job.use_timestamp = use_timestamp;
        self
    }

    /// Sends `body` as it is instead of a JSON payload: `sendRawBody`.
    #[must_use]
    pub fn send_raw_body(mut self, body: impl Into<String>) -> Self {
        self.call_webhook_job.payload = Value::String(body.into());
        self.call_webhook_job.output_type = OutputType::Raw;
        self
    }

    /// Queues the call, after dispatching [`DispatchingWebhookCallEvent`]: `dispatch()`.
    ///
    /// Returns the queued job's ID, as laravel-rust's `queue::dispatch` does: `None` only when
    /// a unique job is skipped. The webhook call job isn't unique, so a queued call returns `Some`.
    ///
    /// # Errors
    ///
    /// Fails with [`CouldNotCallWebhook`] when the URL or (for a signed call) the secret isn't
    /// set, and when the job can't be queued.
    pub async fn dispatch(mut self) -> laravel::Result<Option<JobId>> {
        self.prepare_for_dispatch()?;

        let job = &self.call_webhook_job;
        DispatchingWebhookCallEvent {
            http_verb: job.http_verb.clone(),
            webhook_url: job.webhook_url.clone().unwrap_or_default(),
            payload: job.payload.clone(),
            headers: job.headers.clone(),
            meta: job.meta.clone(),
            tags: job.tags.clone(),
            uuid: job.uuid.clone(),
        }
        .dispatch()
        .await?;

        let mut pending = laravel::queue::dispatch(self.call_webhook_job);
        if let Some(queue) = self.queue {
            pending = pending.on_queue(queue);
        }
        if let Some(connection) = self.connection {
            pending = pending.on_connection(connection);
        }
        pending.await
    }

    /// `dispatchIf`. Returns `None` when `condition` is false, and otherwise what
    /// [`dispatch`](Self::dispatch) returns.
    ///
    /// # Errors
    ///
    /// Fails as [`dispatch`](Self::dispatch) does.
    pub async fn dispatch_if(self, condition: bool) -> laravel::Result<Option<JobId>> {
        if condition {
            return self.dispatch().await;
        }
        Ok(None)
    }

    /// `dispatchUnless`.
    ///
    /// # Errors
    ///
    /// Fails as [`dispatch`](Self::dispatch) does.
    pub async fn dispatch_unless(self, condition: bool) -> laravel::Result<Option<JobId>> {
        self.dispatch_if(!condition).await
    }

    /// Sends the call now, in this process: `dispatchSync()`. As with PHP's `sync` queue, a failed
    /// attempt isn't retried.
    ///
    /// # Errors
    ///
    /// Fails with [`CouldNotCallWebhook`] when the URL or the secret isn't set, and with
    /// [`WebhookCallFailed`](crate::WebhookCallFailed) when the call fails and
    /// `throw_exception_on_failure` is set.
    pub async fn dispatch_sync(mut self) -> laravel::Result<()> {
        self.prepare_for_dispatch()?;

        laravel::queue::dispatch_sync(self.call_webhook_job).await
    }

    /// `dispatchSyncIf`.
    ///
    /// # Errors
    ///
    /// Fails as [`dispatch_sync`](Self::dispatch_sync) does.
    pub async fn dispatch_sync_if(self, condition: bool) -> laravel::Result<()> {
        if condition {
            return self.dispatch_sync().await;
        }
        Ok(())
    }

    /// `dispatchSyncUnless`.
    ///
    /// # Errors
    ///
    /// Fails as [`dispatch_sync`](Self::dispatch_sync) does.
    pub async fn dispatch_sync_unless(self, condition: bool) -> laravel::Result<()> {
        self.dispatch_sync_if(!condition).await
    }

    /// The job that will be dispatched, as it is now.
    pub fn job(&self) -> &CallWebhookJob {
        &self.call_webhook_job
    }

    fn prepare_for_dispatch(&mut self) -> laravel::Result<()> {
        self.call_webhook_job.get_webhook_url()?;

        if self.sign_webhook && self.secret.as_deref().is_none_or(str::is_empty) {
            return Err(CouldNotCallWebhook::secret_not_set().into());
        }

        self.call_webhook_job.prepared_body = None;

        if !self.call_webhook_job.http_verb.eq_ignore_ascii_case("get") {
            self.call_webhook_job.get_body()?;
        }

        self.call_webhook_job.backoff = (1..self.call_webhook_job.tries.max(1))
            .map(|attempt| self.backoff_strategy.wait_in_seconds_after_attempt(attempt))
            .collect();

        self.call_webhook_job.headers = self.get_all_headers()?;

        Ok(())
    }

    fn get_all_headers(&mut self) -> laravel::Result<Vec<(String, String)>> {
        let mut headers = self.headers.clone();

        if let Some(id_header) = &self.webhook_id_header_name
            && !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case(id_header))
        {
            headers.push((id_header.clone(), self.call_webhook_job.uuid.clone()));
        }

        if !self.sign_webhook {
            return Ok(headers);
        }

        let url = self.call_webhook_job.get_webhook_url()?.to_owned();
        let body = self.call_webhook_job.get_body()?;
        let signature = self
            .signer
            .calculate_signature(&url, &body, self.secret.as_deref().unwrap_or_default());

        set_header(&mut headers, &self.signer.signature_header_name(), signature);

        Ok(headers)
    }
}
