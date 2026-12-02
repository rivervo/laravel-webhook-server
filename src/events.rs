//! The package's events: `Spatie\WebhookServer\Events`.

use laravel::event::Event;
use laravel::http::client::Response;
use serde_json::Value;

macro_rules! webhook_call_event {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Event)]
        pub struct $name {
            /// The HTTP verb, such as `post`.
            pub http_verb: String,
            /// The URL the webhook was sent to.
            pub webhook_url: String,
            /// The payload: the JSON value, or a string for a raw body.
            pub payload: Value,
            /// The headers the request was sent with.
            pub headers: Vec<(String, String)>,
            /// The meta data set with `meta`.
            pub meta: Value,
            /// The tags set with `with_tags`.
            pub tags: Vec<String>,
            /// The attempt, starting at 1.
            pub attempt: u32,
            /// The response, when one arrived.
            pub response: Option<Response>,
            /// The type of the error, such as `Status` or `Connection`, when the attempt failed.
            pub error_type: Option<String>,
            /// The error's message, when the attempt failed.
            pub error_message: Option<String>,
            /// The webhook's UUID.
            pub uuid: String,
        }
    };
}

webhook_call_event!(
    /// An attempt received a successful response: `WebhookCallSucceededEvent`.
    WebhookCallSucceededEvent
);

webhook_call_event!(
    /// An attempt failed: `WebhookCallFailedEvent`. Dispatched for every failed attempt,
    /// including the last.
    WebhookCallFailedEvent
);

webhook_call_event!(
    /// The last attempt failed, and the call won't be retried: `FinalWebhookCallFailedEvent`.
    FinalWebhookCallFailedEvent
);

/// A webhook call is about to be queued: `DispatchingWebhookCallEvent`. Not dispatched by
/// `dispatch_sync`, as in PHP.
#[derive(Debug, Clone, Event)]
pub struct DispatchingWebhookCallEvent {
    /// The HTTP verb, such as `post`.
    pub http_verb: String,
    /// The URL the webhook will be sent to.
    pub webhook_url: String,
    /// The payload: the JSON value, or a string for a raw body.
    pub payload: Value,
    /// The headers the request will be sent with.
    pub headers: Vec<(String, String)>,
    /// The meta data set with `meta`.
    pub meta: Value,
    /// The tags set with `with_tags`.
    pub tags: Vec<String>,
    /// The webhook's UUID.
    pub uuid: String,
}
