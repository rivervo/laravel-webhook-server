//! The queued job that sends a webhook: `CallWebhookJob`.

use laravel::http::Method;
use laravel::http::client::{self, Error as ClientError, Response, reqwest};
use laravel::queue::{Attempt, Queueable, job};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::WebhookServerConfig;
use crate::errors::{CouldNotCallWebhook, WebhookCallFailed};
use crate::events::{FinalWebhookCallFailedEvent, WebhookCallFailedEvent, WebhookCallSucceededEvent};

/// How the payload is sent: `outputType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OutputType {
    /// The payload encoded as JSON, the way PHP's `json_encode` encodes it.
    #[default]
    Json,
    /// The payload string as it is, set with `send_raw_body`.
    Raw,
}

/// Sends one webhook request, retrying with the backoff strategy until `tries` attempts have
/// failed: `CallWebhookJob`. [`WebhookCall`](crate::WebhookCall) builds and dispatches it.
///
/// The job's own `tries` option is unlimited: like PHP's job, it counts its attempts against the
/// call's `tries` and releases itself with the strategy's delay.
#[derive(Debug, Clone, Queueable)]
pub struct CallWebhookJob {
    pub webhook_url: Option<String>,
    pub http_verb: String,
    pub proxy: Option<String>,
    pub tries: u32,
    pub retryable_status_codes: Option<Vec<u16>>,
    pub respect_retry_after: bool,
    pub use_retry_jitter: bool,
    pub request_timeout: u64,
    /// The backoff strategy's delay after each attempt, in seconds: entry `n - 1` is the wait
    /// after attempt `n`.
    pub backoff: Vec<u64>,
    pub headers: Vec<(String, String)>,
    pub verify_ssl: bool,
    pub use_timestamp: bool,
    pub throw_exception_on_failure: bool,
    pub payload: Value,
    pub prepared_body: Option<String>,
    pub meta: Value,
    pub tags: Vec<String>,
    pub uuid: String,
    pub output_type: OutputType,
}

#[job(name = "laravel_webhook_server::CallWebhookJob", tries = 4294967295)]
impl CallWebhookJob {
    async fn handle(mut self, attempt: &Attempt) -> laravel::Result<()> {
        let attempts = attempt.number();
        let last_attempt = attempts >= self.tries;

        if self.use_timestamp {
            self.add_timestamp_to_headers();
        }

        let (response, error) = match self.send().await {
            Ok(response) if response.successful() => (Some(response), None),
            Ok(response) => {
                let message = format!("HTTP request returned status code {}", response.status().as_u16());
                (Some(response), Some(("Status".to_owned(), message)))
            }
            Err(Failure::Client(ClientError::Status(response))) => {
                let message = ClientError::Status(response.clone()).to_string();
                (Some(*response), Some(("Status".to_owned(), message)))
            }
            Err(Failure::Client(error @ ClientError::Connection(_))) => {
                (None, Some(("Connection".to_owned(), error.to_string())))
            }
            Err(Failure::Client(error)) => (None, Some(("Invalid".to_owned(), error.to_string()))),
            Err(Failure::Invalid(message)) => (None, Some(("Invalid".to_owned(), message))),
        };

        let stop_retrying = last_attempt || !self.should_retry_response(response.as_ref());
        let retry_delay = Duration::from_secs(self.retry_delay_in_seconds(attempts, response.as_ref()));

        let Some((error_type, error_message)) = error else {
            // A listener's error counts against the call's tries, as in PHP, where the job's
            // `tries` bounds it: the job's own tries are unlimited, so an error returned here
            // would run the call again at once, and forever...
            if let Err(error) = self.event(attempts, response, None).dispatch_succeeded().await {
                Self::listener_failed(attempt, error, stop_retrying, retry_delay);
            }
            return Ok(());
        };

        if !stop_retrying {
            attempt.release(retry_delay);
        }

        let event = self.event(attempts, response, Some((error_type.clone(), error_message.clone())));
        let dispatched = async {
            event.clone().dispatch_failed().await?;
            if stop_retrying {
                event.dispatch_final().await?;
            }
            Ok::<_, laravel::Error>(())
        }
        .await;
        if let Err(error) = dispatched {
            Self::listener_failed(attempt, error, stop_retrying, retry_delay);
            return Ok(());
        }

        if stop_retrying {
            if self.throw_exception_on_failure {
                attempt.fail(WebhookCallFailed {
                    error_type,
                    message: error_message,
                });
            } else {
                attempt.delete();
            }
        }

        Ok(())
    }
}

impl CallWebhookJob {
    /// An event listener failed: retry after the backoff while the call has tries left, and
    /// fail the job for good after the last one.
    fn listener_failed(attempt: &Attempt, error: laravel::Error, stop_retrying: bool, retry_delay: Duration) {
        if stop_retrying {
            attempt.fail(error);
        } else {
            laravel::report(error);
            attempt.release(retry_delay);
        }
    }

    /// The URL the webhook is sent to: `getWebhookUrl`.
    ///
    /// # Errors
    ///
    /// Fails with [`CouldNotCallWebhook::UrlNotSet`] when no URL was set.
    pub fn get_webhook_url(&self) -> Result<&str, CouldNotCallWebhook> {
        self.webhook_url
            .as_deref()
            .filter(|url| !url.is_empty())
            .ok_or(CouldNotCallWebhook::UrlNotSet)
    }

    /// The request body: the prepared body, or the payload encoded: `getBody`.
    ///
    /// # Errors
    ///
    /// Fails when a raw payload isn't a string.
    pub fn get_body(&mut self) -> laravel::Result<String> {
        if let Some(body) = &self.prepared_body {
            return Ok(body.clone());
        }
        let body = self.generate_body()?;
        self.prepared_body = Some(body.clone());
        Ok(body)
    }

    fn generate_body(&self) -> laravel::Result<String> {
        match self.output_type {
            OutputType::Json => Ok(php_json_encode(&self.payload)?),
            OutputType::Raw => match &self.payload {
                Value::String(body) => Ok(body.clone()),
                _ => Err(laravel::Error::msg("The raw webhook payload must be a string.")),
            },
        }
    }

    fn is_get_request(&self) -> bool {
        self.http_verb.eq_ignore_ascii_case("get")
    }

    fn add_timestamp_to_headers(&mut self) {
        let name = laravel::config()
            .section::<WebhookServerConfig>()
            .timestamp_header_name
            .clone();
        let timestamp = laravel::now().timestamp().as_second().to_string();
        set_header(&mut self.headers, &name, timestamp);
    }

    async fn send(&mut self) -> Result<Response, Failure> {
        let url = self
            .get_webhook_url()
            .map_err(|error| Failure::Invalid(error.to_string()))?
            .to_owned();
        let method = Method::from_bytes(self.http_verb.to_ascii_uppercase().as_bytes())
            .map_err(|_| Failure::Invalid(format!("`{}` isn't an HTTP verb", self.http_verb)))?;

        let mut request = client::request(method, url).timeout(Duration::from_secs(self.request_timeout));

        if self.is_get_request() {
            request = request.query(&self.payload);
        } else {
            let body = self.get_body().map_err(|error| Failure::Invalid(error.to_string()))?;
            let content_type = header(&self.headers, "content-type")
                .unwrap_or("application/json")
                .to_owned();
            request = request.body(body, content_type);
        }

        for (name, value) in &self.headers {
            request = request.header(name, value);
        }

        let verify_ssl = self.verify_ssl;
        if !verify_ssl || self.proxy.is_some() {
            let proxy = self
                .proxy
                .as_deref()
                .map(reqwest::Proxy::all)
                .transpose()
                .map_err(|error| Failure::Invalid(format!("the proxy is invalid: {error}")))?;
            request = request.configure_transport(move |mut transport| {
                if !verify_ssl {
                    transport = transport.danger_accept_invalid_certs(true);
                }
                if let Some(proxy) = &proxy {
                    transport = transport.proxy(proxy.clone());
                }
                transport
            });
        }

        request.send().await.map_err(Failure::Client)
    }

    fn should_retry_response(&self, response: Option<&Response>) -> bool {
        let Some(response) = response else {
            return true;
        };
        let Some(codes) = &self.retryable_status_codes else {
            return true;
        };
        codes.contains(&response.status().as_u16())
    }

    fn retry_delay_in_seconds(&self, attempts: u32, response: Option<&Response>) -> u64 {
        let index = usize::try_from(attempts.saturating_sub(1)).unwrap_or(usize::MAX);
        let mut delay = self
            .backoff
            .get(index)
            .or(self.backoff.last())
            .copied()
            .unwrap_or_default();

        if self.use_retry_jitter {
            delay = fastrand::u64(0..=delay);
        }

        if self.respect_retry_after {
            delay = delay.max(retry_after_in_seconds(response).unwrap_or_default());
        }

        delay
    }

    fn event(&self, attempt: u32, response: Option<Response>, error: Option<(String, String)>) -> Outcome {
        let (error_type, error_message) = error.unzip();
        Outcome(WebhookCallSucceededEvent {
            http_verb: self.http_verb.clone(),
            webhook_url: self.webhook_url.clone().unwrap_or_default(),
            payload: self.payload.clone(),
            headers: self.headers.clone(),
            meta: self.meta.clone(),
            tags: self.tags.clone(),
            attempt,
            response,
            error_type,
            error_message,
            uuid: self.uuid.clone(),
        })
    }
}

/// The fields every webhook call event shares, before choosing which event to dispatch.
#[derive(Clone)]
struct Outcome(WebhookCallSucceededEvent);

macro_rules! convert {
    ($from:expr, $to:ident) => {{
        let event = $from;
        crate::events::$to {
            http_verb: event.http_verb,
            webhook_url: event.webhook_url,
            payload: event.payload,
            headers: event.headers,
            meta: event.meta,
            tags: event.tags,
            attempt: event.attempt,
            response: event.response,
            error_type: event.error_type,
            error_message: event.error_message,
            uuid: event.uuid,
        }
    }};
}

impl Outcome {
    async fn dispatch_succeeded(self) -> laravel::Result<()> {
        self.0.dispatch().await
    }

    async fn dispatch_failed(self) -> laravel::Result<()> {
        let event: WebhookCallFailedEvent = convert!(self.0, WebhookCallFailedEvent);
        event.dispatch().await
    }

    async fn dispatch_final(self) -> laravel::Result<()> {
        let event: FinalWebhookCallFailedEvent = convert!(self.0, FinalWebhookCallFailedEvent);
        event.dispatch().await
    }
}

/// Why a request wasn't answered.
enum Failure {
    Client(ClientError),
    Invalid(String),
}

/// The first value of the header `name`, compared without case.
pub(crate) fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Sets the header `name`, replacing a header with exactly that name, as a PHP array key does.
pub(crate) fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    match headers.iter_mut().find(|(key, _)| key == name) {
        Some((_, existing)) => *existing = value,
        None => headers.push((name.to_owned(), value)),
    }
}

/// The seconds a `Retry-After` header asks to wait: a number of seconds, or an HTTP date.
fn retry_after_in_seconds(response: Option<&Response>) -> Option<u64> {
    let retry_after = response?.header("retry-after")?.trim();

    if !retry_after.is_empty() && retry_after.bytes().all(|byte| byte.is_ascii_digit()) {
        return retry_after.parse::<u64>().ok();
    }

    let date = httpdate::parse_http_date(retry_after).ok()?;
    let now = std::time::UNIX_EPOCH
        + std::time::Duration::from_secs(laravel::now().timestamp().as_second().max(0).unsigned_abs());
    Some(date.duration_since(now).map(|wait| wait.as_secs()).unwrap_or_default())
}

/// `json_encode($payload)`: JSON with PHP's default escaping, `\/` for slashes and `\uXXXX` for
/// characters outside ASCII, so a body signs the same as in PHP.
pub(crate) fn php_json_encode(payload: &Value) -> Result<String, serde_json::Error> {
    let json = serde_json::to_string(payload)?;
    let mut encoded = String::with_capacity(json.len());
    for character in json.chars() {
        match character {
            '/' => encoded.push_str("\\/"),
            character if character.is_ascii() => encoded.push(character),
            character => {
                let mut units = [0; 2];
                for unit in character.encode_utf16(&mut units) {
                    encoded.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    Ok(encoded)
}
