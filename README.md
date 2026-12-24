# Send webhooks from Laravel Rust

`laravel-webhook-server` is a port of [spatie/laravel-webhook-server](https://github.com/spatie/laravel-webhook-server) to [Laravel Rust](https://crates.io/crates/laravel-rust). It sends signed webhooks: it encodes the payload as JSON, signs it with a secret, and calls the receiving app from a queued job that retries with a backoff strategy.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official Spatie package. It follows spatie/laravel-webhook-server **4.0.0**: the same settings, signature, headers, retries, backoff, and events, with Rust naming. All credit for the design goes to [Spatie](https://spatie.be) and the package's contributors.

To receive webhooks, take a look at [laravel-webhook-client](https://github.com/rivervo/laravel-webhook-client), which verifies this package's signature out of the box.

- [Installation](#installation)
- [Usage](#usage)
- [Send webhook synchronously](#send-webhook-synchronously)
- [Conditionally sending webhooks](#conditionally-sending-webhooks)
- [How signing requests work](#how-signing-requests-work)
- [Skip signing request](#skip-signing-request)
- [Customizing signing requests](#customizing-signing-requests)
- [Delivery IDs](#delivery-ids)
- [Use timestamp](#use-timestamp)
- [Retrying failed webhooks](#retrying-failed-webhooks)
- [Customizing the HTTP verb, headers, proxy and SSL](#customizing-the-http-verb-headers-proxy-and-ssl)
- [Adding meta information and tags](#adding-meta-information-and-tags)
- [Exception handling](#exception-handling)
- [Sending raw string body instead of JSON](#sending-raw-string-body-instead-of-json)
- [Events](#events)
- [Testing](#testing)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [License](#license)

## Installation

```shell
cargo add laravel-webhook-server
```

Register the service provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_webhook_server::WebhookServerServiceProvider);
    })
```

The settings of `config/webhook-server.php` live in `WebhookServerConfig`, with the same defaults (PHP's config has no environment variables, so neither does this one):

| Setting | Default |
| --- | --- |
| `queue` | `default` |
| `connection` | `None` (the default connection) |
| `http_verb` | `post` |
| `proxy` | `None` |
| `signer` | `DefaultSigner` |
| `signature_header_name` | `Signature` |
| `timestamp_header_name` | `Timestamp` |
| `webhook_id_header_name` | `Some("Webhook-Id")` |
| `headers` | `Content-Type: application/json` |
| `timeout_in_seconds` | `3` |
| `tries` | `3` |
| `backoff_strategy` | `ExponentialBackoffStrategy` |
| `retryable_status_codes` | `None` (every unsuccessful status) |
| `respect_retry_after` | `false` |
| `retry_with_jitter` | `false` |
| `verify_ssl` | `true` |
| `throw_exception_on_failure` | `false` |
| `tags` | none |

```rust
use laravel_webhook_server::WebhookServerConfig;

Application::configure()
    .with_config(|config, _| {
        let webhooks = config.section_mut::<WebhookServerConfig>();
        webhooks.queue = "webhooks".to_owned();
        webhooks.tries = 5;
    })
```

Webhooks are sent from a queued job, so run a queue worker.

## Usage

This is the simplest way to call a webhook:

```rust
use laravel_webhook_server::WebhookCall;
use serde_json::json;

WebhookCall::create()
    .url("https://other-app.com/webhooks")
    .payload(json!({ "key": "value" }))
    .use_secret("sign-using-this-secret")
    .dispatch()
    .await?;
```

This sends a `POST` request to `https://other-app.com/webhooks`. The body is the payload encoded as JSON, and the `Signature` header holds a signature the receiving app can use to verify the payload hasn't been tampered with. Dispatching fires `DispatchingWebhookCallEvent`.

If the receiving app doesn't respond with a `2xx` status, the call is retried after 10 seconds, and a final time after 100 more seconds. Should that attempt fail, `FinalWebhookCallFailedEvent` is dispatched.

## Send webhook synchronously

`dispatch_sync` sends the webhook now, in this process, instead of queueing it. As with PHP's `sync` queue, a failed attempt isn't retried:

```rust
WebhookCall::create()
    // ...
    .dispatch_sync()
    .await?;
```

## Conditionally sending webhooks

```rust
WebhookCall::create() /* ... */ .dispatch_if(condition).await?;
WebhookCall::create() /* ... */ .dispatch_unless(condition).await?;
WebhookCall::create() /* ... */ .dispatch_sync_if(condition).await?;
WebhookCall::create() /* ... */ .dispatch_sync_unless(condition).await?;
```

## How signing requests work

The `Signature` header holds the lowercase hex HMAC-SHA256 of the request body, keyed with the secret given to `use_secret`:

```php
$signature = hash_hmac('sha256', $body, $secret);
```

The payload is encoded once, before dispatching, exactly as PHP's `json_encode` encodes it (`\/` for slashes and `\uXXXX` for characters outside ASCII, keys in insertion order), so a Rust and a PHP sender produce the same body and signature for the same payload. Every attempt sends that same body. Raw bodies are signed as they are. `GET` webhooks send the payload as query parameters and sign its JSON representation.

## Skip signing request

We don't recommend it, but `do_not_sign` sends the call without the `Signature` header, and no secret is needed:

```rust
WebhookCall::create().do_not_sign() /* ... */;
```

## Customizing signing requests

A signer implements `Signer`:

```rust
use laravel_webhook_server::Signer;

#[derive(Debug)]
pub struct YourCustomSigner;

impl Signer for YourCustomSigner {
    fn signature_header_name(&self) -> String {
        "X-Signature".to_owned()
    }

    fn calculate_signature(&self, webhook_url: &str, body: &str, secret: &str) -> String {
        // ...
    }
}
```

Make it the default with `config.section_mut::<WebhookServerConfig>().signer = Arc::new(YourCustomSigner)`, or use it for one call with `.sign_using(YourCustomSigner)`. To only rename the header, set `signature_header_name`. Signers receive the already encoded body; don't encode it again.

## Delivery IDs

Every webhook includes a `Webhook-Id` header holding its UUID, the same on every retry, so a receiver can deduplicate deliveries. Set your own ID with `.uuid("your-delivery-id")`. Rename or disable the header with the `webhook_id_header_name` setting, or per call with `.with_webhook_id_header(Some("X-Delivery-Id".into()))` / `.with_webhook_id_header(None)`. A header with that name you set yourself takes precedence, whatever its case.

## Use timestamp

`.use_timestamp(true)` adds the `Timestamp` header with the Unix time of each attempt. The default signer doesn't sign it.

## Retrying failed webhooks

A call fails when the receiving app doesn't respond with a `2xx` status within `timeout_in_seconds` (3). Per call:

```rust
WebhookCall::create()
    .timeout_in_seconds(5)
    .maximum_tries(5)
    // ...
```

Between attempts, `ExponentialBackoffStrategy` waits 10, 100, 1,000 and 10,000 seconds, then 100,000 seconds (about 27 hours). Implement `BackoffStrategy` for your own:

```rust
use laravel_webhook_server::BackoffStrategy;

#[derive(Debug)]
pub struct EveryMinute;

impl BackoffStrategy for EveryMinute {
    fn wait_in_seconds_after_attempt(&self, _attempt: u32) -> u64 {
        60
    }
}

WebhookCall::create().use_backoff_strategy(EveryMinute) /* ... */;
```

or make it the default with the `backoff_strategy` setting. Retries release the job back onto its queue with a delay, so make sure the delays fit your queue driver (Amazon SQS allows at most 15 minutes).

### Response-aware retries

```rust
WebhookCall::create()
    .url("https://other-app.com/webhooks")
    .payload(json!({ "key": "value" }))
    .use_secret("your-secret")
    .retry_on(Some(vec![408, 425, 429, 500, 502, 503, 504]))
    .respect_retry_after(true)
    .with_jitter(true)
    .dispatch()
    .await?;
```

`retry_on(None)` retries every unsuccessful status; `retry_on(Some(vec![]))` retries none (connection failures are still retried). A status that isn't retried fires both `WebhookCallFailedEvent` and `FinalWebhookCallFailedEvent` at once. `respect_retry_after` reads a number of seconds or an HTTP date from `Retry-After` as a minimum delay; invalid values are ignored. `with_jitter` picks a random delay between zero and the strategy's delay, raised to `Retry-After` when both are on.

## Customizing the HTTP verb, headers, proxy and SSL

```rust
WebhookCall::create()
    .use_http_verb("put")
    .with_headers([("Another-Header", "Value of Another Header")])
    .use_proxy(Some("http://proxy.server:3128".to_owned()))
    .do_not_verify_ssl()
    // ...
```

`with_headers` adds to the `headers` setting and replaces headers of the same name.

## Adding meta information and tags

`.meta(json!({ .. }))` adds data that isn't sent but is passed to the events. `.with_tags(["tag"])` sets the tags passed to the events (`withTags`).

## Exception handling

Listen for `WebhookCallFailedEvent` and `FinalWebhookCallFailedEvent` to handle failures. By default a call whose last attempt fails is deleted from the queue. With `.throw_exception_on_failure(true)` (or the `throw_exception_on_failure` setting) the job fails with `WebhookCallFailed` instead, so it's recorded with the failed jobs, and `dispatch_sync` returns that error.

## Sending raw string body instead of JSON

```rust
WebhookCall::create()
    .url("https://other-app.com/webhooks")
    .send_raw_body("<root>someXMLContent</root>")
    .with_headers([("Content-Type", "application/xml")])
    .use_secret("your-secret")
    .dispatch()
    .await?;
```

The events then carry the body as a string payload.

## Events

- `DispatchingWebhookCallEvent`: right before the call is queued.
- `WebhookCallSucceededEvent`: the receiving app responded with a `2xx` status.
- `WebhookCallFailedEvent`: an attempt failed: another status, or no response at all.
- `FinalWebhookCallFailedEvent`: the last attempt failed.

All of them have `http_verb`, `webhook_url`, `payload`, `headers` (including the signature header), `meta`, `tags` and `uuid`. Except for `DispatchingWebhookCallEvent`, they also have `attempt`, `response` (the HTTP client's `Response`, or `None`), `error_type` and `error_message`.

## Testing

```shell
cargo test
```

The tests port the PHP package's `WebhookTest`, `CallWebhookJobTest`, `RetryPolicyTest`, `DefaultSignerTest` and `ExponentialBackoffStrategyTest` with the HTTP, queue and event fakes, and send webhooks to [laravel-webhook-client](https://github.com/rivervo/laravel-webhook-client) to check that both sides agree on the signature (a dev-dependency only).

In your own tests, fake the queue and assert on the pushed `CallWebhookJob`, or fake the HTTP client and run the job:

```rust
let jobs = laravel::queue::fake();
// ...
jobs.assert_pushed_where::<CallWebhookJob>(|pushed| pushed.job().webhook_url.as_deref() == Some("https://other-app.com/webhooks"));
```

## Differences from PHP

- Classes in the config (`signer`, `backoff_strategy`) are trait objects in `WebhookServerConfig`; per call, `sign_using` and `use_backoff_strategy` take a value instead of a class name, so PHP's `InvalidSigner` and `InvalidBackoffStrategy` errors can't happen.
- The backoff strategy runs when the call is dispatched: the job stores the delay after each attempt instead of the strategy's class. A strategy that depends on the time of the retry would see the dispatch time.
- The job's own `tries` option is unlimited; it counts attempts against the call's `tries` and releases itself, as PHP's job does.
- `error_type` is `Status` (an unsuccessful status), `Connection` (no response) or `Invalid` (the request couldn't be built) instead of PHP's exception class names.
- `with_headers` takes name/value pairs; a header has one value.
- When the headers have no `Content-Type`, a body is sent as `application/json`; Guzzle sends no content type then.
- `dispatch` returns the queued job's ID (`Option<JobId>`, as laravel-rust's `queue::dispatch` does) rather than a `PendingDispatch`.
- `on_queue` / `on_connection` take `Option<String>`.

## Not yet ported (planned for a later release)

- `webhook_job`: replacing `CallWebhookJob` with a subclass (for example to override `generateBody`).
- `mutualTls()` and `verify_ssl` with a certificate authority path; `verify_ssl` is a `bool` in the port.
- `transferStats` on the events.
- Queued listeners of the events (the events don't derive `Queueable`, and the response isn't serialized).
- Proxies per scheme (PHP's proxy array); the port takes one proxy URL for all requests.
- Horizon tags: tags are passed to the events, but Laravel Rust's queue has no job tags.

## License

MIT. See [LICENSE.md](LICENSE.md).
