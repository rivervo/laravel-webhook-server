//! `WebhookTest`, `DefaultSignerTest` and `ExponentialBackoffStrategyTest`.

mod common;

use common::base_webhook;
use laravel::event;
use laravel::queue;
use laravel::testing::prelude::*;
use laravel_webhook_server::{
    BackoffStrategy, CallWebhookJob, CouldNotCallWebhook, DefaultSigner, DispatchingWebhookCallEvent,
    ExponentialBackoffStrategy, Signer, WebhookCall, WebhookServerConfig,
};
use serde_json::json;

fn header<'a>(job: &'a CallWebhookJob, name: &str) -> Option<&'a str> {
    job.headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[laravel::test(app = common::create)]
async fn it_can_dispatch_a_job_that_calls_a_webhook(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    let url = "https://localhost";
    WebhookCall::create()
        .url(url)
        .use_secret("123")
        .payload(json!({ "a": 1 }))
        .dispatch()
        .await?;

    jobs.assert_pushed_where::<CallWebhookJob>(|pushed| {
        let job = pushed.job();
        assert_eq!(pushed.queue(), "default");
        assert_eq!(job.webhook_url.as_deref(), Some(url));
        assert_eq!(job.http_verb, "post");
        assert_eq!(job.tries, 3);
        assert_eq!(job.request_timeout, 3);
        assert_eq!(job.backoff, vec![10, 100]);
        assert!(job.verify_ssl);
        assert_eq!(job.payload, json!({ "a": 1 }));
        assert_eq!(header(job, "Content-Type"), Some("application/json"));
        assert_eq!(header(job, "Webhook-Id"), Some(job.uuid.as_str()));
        assert_eq!(
            header(job, "Signature"),
            Some(
                DefaultSigner::default()
                    .calculate_signature(url, r#"{"a":1}"#, "123")
                    .as_str()
            )
        );
        true
    });

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_keep_default_config_headers_and_set_new_ones(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    base_webhook()
        .with_headers([("User-Agent", "Spatie/Laravel-Webhook-Server")])
        .dispatch()
        .await?;

    jobs.assert_pushed_where::<CallWebhookJob>(|pushed| {
        header(pushed.job(), "Content-Type") == Some("application/json")
            && header(pushed.job(), "User-Agent") == Some("Spatie/Laravel-Webhook-Server")
    });

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_override_default_config_headers(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    base_webhook()
        .with_headers([("Content-Type", "text/plain")])
        .dispatch()
        .await?;

    jobs.assert_pushed_where::<CallWebhookJob>(|pushed| header(pushed.job(), "Content-Type") == Some("text/plain"));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_override_the_queue(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    base_webhook().on_queue(Some("webhooks".to_owned())).dispatch().await?;

    jobs.assert_pushed_where::<CallWebhookJob>(|pushed| pushed.queue() == "webhooks");

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_will_throw_an_exception_when_calling_a_webhook_without_proving_an_url(_app: Application) {
    let error = WebhookCall::create().use_secret("abc").dispatch().await.unwrap_err();

    assert_eq!(
        error.downcast_ref::<CouldNotCallWebhook>(),
        Some(&CouldNotCallWebhook::UrlNotSet)
    );
}

#[laravel::test(app = common::create)]
async fn it_will_throw_an_exception_when_no_secret_has_been_set(_app: Application) {
    let error = WebhookCall::create()
        .url("https://localhost")
        .dispatch()
        .await
        .unwrap_err();

    assert_eq!(
        error.downcast_ref::<CouldNotCallWebhook>(),
        Some(&CouldNotCallWebhook::SecretNotSet)
    );
}

#[laravel::test(app = common::create)]
async fn it_will_not_throw_an_exception_if_there_is_no_secret_and_the_request_should_not_be_signed(
    _app: Application,
) -> laravel::Result<()> {
    let jobs = queue::fake();

    WebhookCall::create()
        .url("https://localhost")
        .do_not_sign()
        .dispatch()
        .await?;

    jobs.assert_pushed_where::<CallWebhookJob>(|pushed| header(pushed.job(), "Signature").is_none());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_get_the_uuid_property(_app: Application) {
    let call = base_webhook().uuid("my-unique-identifier");

    assert_eq!(call.get_uuid(), "my-unique-identifier");
}

#[laravel::test(app = common::create)]
async fn it_dispatches_only_when_the_condition_allows(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    assert!(base_webhook().dispatch_if(true).await?.is_some());
    assert!(base_webhook().dispatch_if(false).await?.is_none());
    assert!(base_webhook().dispatch_unless(true).await?.is_none());
    assert!(base_webhook().dispatch_unless(false).await?.is_some());

    jobs.assert_pushed_times::<CallWebhookJob>(2);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_will_fire_an_event_right_before_the_webhook_is_initially_dispatched(
    _app: Application,
) -> laravel::Result<()> {
    let _jobs = queue::fake();
    let events = event::fake();

    base_webhook()
        .meta(json!({ "some": "data" }))
        .with_tags(["a"])
        .dispatch()
        .await?;

    events.assert_dispatched_where::<DispatchingWebhookCallEvent>(|event| {
        event.webhook_url == "https://example.com/webhooks"
            && event.payload == json!({ "a": 1 })
            && event.meta == json!({ "some": "data" })
            && event.tags == ["a"]
            && event.http_verb == "post"
    });

    Ok(())
}

#[laravel::test]
async fn it_uses_the_configured_settings() -> laravel::Result<()> {
    let app = common::configure()
        .with_config(|config, _| {
            let webhooks = config.section_mut::<WebhookServerConfig>();
            webhooks.tries = 5;
            webhooks.queue = "webhooks".to_owned();
            webhooks.webhook_id_header_name = None;
        })
        .create();

    app.scope(async || {
        let jobs = queue::fake();
        base_webhook().dispatch().await?;
        jobs.assert_pushed_where::<CallWebhookJob>(|pushed| {
            pushed.queue() == "webhooks"
                && pushed.job().tries == 5
                && pushed.job().backoff == vec![10, 100, 1_000, 10_000]
                && header(pushed.job(), "Webhook-Id").is_none()
        });
        Ok(())
    })
    .await
}

#[test]
fn default_signer_can_calculate_a_signature_for_a_given_payload_and_secret() {
    let signer = DefaultSigner::new("Signature");

    let signature = signer.calculate_signature("https://my.app/webhooks", r#"{"a":"1"}"#, "abc");

    assert_eq!(
        signature,
        "345611a3626cf5e080a7a412184001882ab231b8bdb465dc76dbf709f01f210a"
    );
    assert_eq!(signer.signature_header_name(), "Signature");
}

#[test]
fn exponential_backoff_can_return_the_wait_in_seconds_after_a_certain_attempts() {
    let strategy = ExponentialBackoffStrategy;

    assert_eq!(strategy.wait_in_seconds_after_attempt(1), 10);
    assert_eq!(strategy.wait_in_seconds_after_attempt(2), 100);
    assert_eq!(strategy.wait_in_seconds_after_attempt(3), 1_000);
    assert_eq!(strategy.wait_in_seconds_after_attempt(4), 10_000);
    assert_eq!(strategy.wait_in_seconds_after_attempt(5), 100_000);
    assert_eq!(strategy.wait_in_seconds_after_attempt(6), 100_000);
}
