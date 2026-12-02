//! `CallWebhookJobTest` and `RetryPolicyTest`.

mod common;

use common::base_webhook;
use laravel::event;
use laravel::http::Method;
use laravel::http::client;
use laravel::queue;
use laravel::testing::RunsJobs;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel_webhook_server::{
    CallWebhookJob, FinalWebhookCallFailedEvent, WebhookCall, WebhookCallFailed, WebhookCallFailedEvent,
    WebhookCallSucceededEvent,
};
use serde_json::json;

const SIGNATURE: &str = "1f14a62b15ba5095326d6c75c3e2e6b462dd71e1c4b7fbdac0f32309adb7be5f";

/// Dispatches `call` to the queue fake and returns the job it pushed.
async fn pushed(call: WebhookCall) -> CallWebhookJob {
    let jobs = queue::fake();
    call.dispatch().await.unwrap();
    let pushed = jobs.pushed::<CallWebhookJob>();
    pushed[0].job().clone()
}

#[laravel::test(app = common::create)]
async fn it_can_make_a_webhook_call(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    let job = pushed(base_webhook()).await;
    app.job(job).await.assert_succeeded();

    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == "https://example.com/webhooks"
            && request.body() == br#"{"a":1}"#
            && request.has_header("content-type", "application/json")
            && request.has_header("signature", SIGNATURE)
    });
}

#[laravel::test(app = common::create)]
async fn it_can_make_a_synchronous_webhook_call(_app: Application) -> laravel::Result<()> {
    let _events = event::fake();
    let http = client::fake();

    base_webhook().dispatch_sync().await?;

    http.assert_sent(|request| request.method() == Method::POST && request.body() == br#"{"a":1}"#);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_use_a_different_http_verb(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    app.job(pushed(base_webhook().use_http_verb("put")).await)
        .await
        .assert_succeeded();

    http.assert_sent(|request| request.method() == Method::PUT);
}

#[laravel::test(app = common::create)]
async fn it_uses_query_parameters_when_the_http_verb_is_get(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    app.job(pushed(base_webhook().use_http_verb("get")).await)
        .await
        .assert_succeeded();

    http.assert_sent(|request| {
        request.method() == Method::GET
            && request.url() == "https://example.com/webhooks?a=1"
            && request.body().is_empty()
            && request.has_header("signature", SIGNATURE)
    });
}

#[laravel::test(app = common::create)]
async fn it_can_add_extra_headers(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    let call = base_webhook().with_headers([("header1", "value1"), ("header2", "value2")]);
    app.job(pushed(call).await).await.assert_succeeded();

    http.assert_sent(|request| {
        request.has_header("content-type", "application/json")
            && request.has_header("signature", SIGNATURE)
            && request.has_header("header1", "value1")
            && request.has_header("header2", "value2")
    });
}

#[laravel::test(app = common::create)]
async fn it_will_not_set_a_signature_header_when_the_request_should_not_be_signed(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    app.job(pushed(base_webhook().do_not_sign()).await)
        .await
        .assert_succeeded();

    http.assert_sent(|request| request.header("signature").is_none());
}

#[laravel::test(app = common::create)]
async fn by_default_it_will_retry_3_times_with_the_exponential_backoff_strategy(app: Application) {
    for status in [302, 422, 500] {
        let events = event::fake();
        let http = client::fake().with("*", status);
        let job = pushed(base_webhook()).await;

        app.job(job.clone()).await.assert_released_after(10.seconds());
        events.assert_dispatched_times::<WebhookCallFailedEvent>(1);

        app.job(job.clone())
            .attempt(2)
            .await
            .assert_released_after(100.seconds());
        events.assert_dispatched_times::<WebhookCallFailedEvent>(2);

        app.job(job).attempt(3).await.assert_deleted();
        events.assert_dispatched_times::<WebhookCallFailedEvent>(3);
        events.assert_dispatched_times::<FinalWebhookCallFailedEvent>(1);
        http.assert_sent_count(3);
    }
}

#[laravel::test(app = common::create)]
async fn it_only_considers_a_2xx_response_successful(app: Application) {
    for (status, successful) in [
        (200, true),
        (204, true),
        (299, true),
        (300, false),
        (302, false),
        (304, false),
        (399, false),
        (400, false),
        (500, false),
    ] {
        let events = event::fake();
        let _http = client::fake().with("*", status);

        app.job(pushed(base_webhook().maximum_tries(1)).await).await;

        let has_status = |response: &Option<client::Response>| {
            response.as_ref().map(|response| response.status().as_u16()) == Some(status)
        };
        if successful {
            events.assert_dispatched_where::<WebhookCallSucceededEvent>(|event| has_status(&event.response));
            events.assert_not_dispatched::<WebhookCallFailedEvent>();
            events.assert_not_dispatched::<FinalWebhookCallFailedEvent>();
        } else {
            events.assert_dispatched_where::<WebhookCallFailedEvent>(|event| has_status(&event.response));
            events.assert_dispatched_where::<FinalWebhookCallFailedEvent>(|event| has_status(&event.response));
            events.assert_not_dispatched::<WebhookCallSucceededEvent>();
        }
    }
}

#[laravel::test(app = common::create)]
async fn it_sets_the_response_and_error_fields_when_the_remote_app_responds_with_an_error(app: Application) {
    for status in [422, 500] {
        let events = event::fake();
        let _http = client::fake().with("*", status);

        app.job(pushed(base_webhook()).await).await;

        events.assert_dispatched_where::<WebhookCallFailedEvent>(|event| {
            event.response.as_ref().map(|response| response.status().as_u16()) == Some(status)
                && event.error_type.as_deref() == Some("Status")
                && event
                    .error_message
                    .as_deref()
                    .is_some_and(|message| message.contains(&status.to_string()))
                && event.attempt == 1
        });
    }
}

#[laravel::test(app = common::create)]
async fn it_sets_the_error_fields_on_connection_failure(app: Application) {
    let events = event::fake();
    let _http = client::fake().with("*", client::failed_connection());

    app.job(pushed(base_webhook()).await)
        .await
        .assert_released_after(10.seconds());

    events.assert_dispatched_where::<WebhookCallFailedEvent>(|event| {
        event.response.is_none()
            && event.error_type.as_deref() == Some("Connection")
            && event
                .error_message
                .as_deref()
                .is_some_and(|message| !message.is_empty())
    });
}

#[laravel::test(app = common::create)]
async fn it_fails_the_job_when_throw_exception_on_failure_is_set(app: Application) {
    let _events = event::fake();
    let _http = client::fake().with("*", client::failed_connection());

    let call = base_webhook().maximum_tries(1).throw_exception_on_failure(true);
    app.job(pushed(call).await)
        .await
        .assert_failed_with::<WebhookCallFailed>();
}

#[laravel::test(app = common::create)]
async fn dispatch_sync_returns_the_error_when_throw_exception_on_failure_is_set(_app: Application) {
    let _events = event::fake();
    let _http = client::fake().with("*", 500);

    let error = base_webhook()
        .maximum_tries(1)
        .throw_exception_on_failure(true)
        .dispatch_sync()
        .await
        .unwrap_err();

    assert!(error.downcast_ref::<WebhookCallFailed>().is_some());
}

#[laravel::test(app = common::create)]
async fn it_sends_raw_body_data_if_raw_body_is_set(app: Application) {
    let events = event::fake();
    let http = client::fake();

    let call = WebhookCall::create()
        .url("https://example.com/webhooks")
        .send_raw_body("<xml>anotherOption</xml>")
        .do_not_sign();
    app.job(pushed(call).await).await.assert_succeeded();

    http.assert_sent(|request| request.body() == b"<xml>anotherOption</xml>");
    events.assert_dispatched_where::<WebhookCallSucceededEvent>(|event| event.payload == "<xml>anotherOption</xml>");
}

#[laravel::test(app = common::create)]
async fn it_signs_raw_request_bodies_without_changing_their_bytes(app: Application) {
    for body in ["", "<xml>café & data</xml>\n", " { \"value\": 2 } "] {
        let _events = event::fake();
        let http = client::fake();

        app.job(pushed(base_webhook().send_raw_body(body)).await)
            .await
            .assert_succeeded();

        let signature = laravel_webhook_client::compute_signature(body.as_bytes(), "abc");
        http.assert_sent(|request| request.body() == body.as_bytes() && request.has_header("signature", &signature));
    }
}

#[laravel::test(app = common::create)]
async fn it_encodes_the_payload_like_php_json_encode(app: Application) {
    let _events = event::fake();
    let http = client::fake();

    let call = base_webhook().payload(json!({ "url": "https://example.com/a", "name": "café ☕ 😀", "z": 1, "a": 2 }));
    app.job(pushed(call).await).await.assert_succeeded();

    // `json_encode(['url' => ..., 'name' => ..., 'z' => 1, 'a' => 2])` in PHP...
    let php = r#"{"url":"https:\/\/example.com\/a","name":"caf\u00e9 \u2615 \ud83d\ude00","z":1,"a":2}"#;
    let signature = laravel_webhook_client::compute_signature(php.as_bytes(), "abc");
    let sent = http.sent();
    assert_eq!(String::from_utf8_lossy(sent[0].body()), php);
    assert_eq!(sent[0].header("signature"), Some(signature.as_str()));
}

#[laravel::test(app = common::create)]
async fn it_sets_the_timestamp_header_when_using_the_timestamp_option(app: Application) {
    let events = event::fake();
    let http = client::fake();
    app.freeze_time();
    let timestamp = laravel::now().timestamp().as_second().to_string();

    app.job(pushed(base_webhook().use_timestamp(true)).await)
        .await
        .assert_succeeded();

    http.assert_sent(|request| request.has_header("timestamp", &timestamp));
    events.assert_dispatched_where::<WebhookCallSucceededEvent>(|event| {
        event
            .headers
            .iter()
            .any(|(name, value)| name == "Timestamp" && *value == timestamp)
    });
}

#[laravel::test(app = common::create)]
async fn it_allows_configuring_or_disabling_the_delivery_id_header(app: Application) {
    for header in [None, Some("X-Delivery-Id")] {
        let _events = event::fake();
        let http = client::fake();

        let call = base_webhook()
            .uuid("delivery-42")
            .do_not_sign()
            .with_webhook_id_header(header.map(str::to_owned));
        app.job(pushed(call).await).await.assert_succeeded();

        http.assert_sent(|request| {
            request.header("webhook-id").is_none()
                && header.is_none_or(|header| request.header(header) == Some("delivery-42"))
        });
    }
}

#[laravel::test(app = common::create)]
async fn it_preserves_an_explicitly_supplied_delivery_id_header_regardless_of_casing(_app: Application) {
    let _events = event::fake();
    let http = client::fake();

    base_webhook()
        .with_headers([("wEbHoOk-Id", "external-id")])
        .dispatch_sync()
        .await
        .unwrap();

    http.assert_sent(|request| request.header("webhook-id") == Some("external-id"));
}

#[laravel::test(app = common::create)]
async fn it_only_retries_the_selected_unsuccessful_http_statuses(app: Application) {
    for (status, retry) in [(429, true), (503, true), (500, false), (404, false)] {
        let _events = event::fake();
        let _http = client::fake().with("*", status);

        let result = app
            .job(pushed(base_webhook().retry_on(Some(vec![429, 503]))).await)
            .await;
        if retry {
            result.assert_released_after(10.seconds());
        } else {
            result.assert_deleted();
        }
    }
}

#[laravel::test(app = common::create)]
async fn it_continues_retrying_connection_failures_when_no_http_statuses_are_retryable(app: Application) {
    let _events = event::fake();
    let _http = client::fake().with("*", client::failed_connection());

    app.job(pushed(base_webhook().retry_on(Some(Vec::new()))).await)
        .await
        .assert_released_after(10.seconds());
}

#[laravel::test(app = common::create)]
async fn it_honors_retry_after_as_a_minimum_and_ignores_malformed_values(app: Application) {
    app.travel_to("2026-01-01T00:00:00Z".parse::<laravel::time::Timestamp>().unwrap());
    app.freeze_time();

    for (retry_after, delay) in [
        ("120", 120),
        ("5", 10),
        ("Thu, 01 Jan 2026 00:05:00 GMT", 300),
        ("soon", 10),
        ("-5", 10),
    ] {
        let _events = event::fake();
        let _http = client::fake().with("*", client::response().status(503).header("Retry-After", retry_after));

        app.job(pushed(base_webhook().respect_retry_after(true)).await)
            .await
            .assert_released_after(delay.seconds());
    }
}

#[laravel::test(app = common::create)]
async fn it_ignores_retry_after_by_default(app: Application) {
    let _events = event::fake();
    let _http = client::fake().with("*", client::response().status(503).header("Retry-After", "120"));

    app.job(pushed(base_webhook()).await)
        .await
        .assert_released_after(10.seconds());
}

#[laravel::test(app = common::create)]
async fn it_applies_full_jitter_without_shortening_retry_after(app: Application) {
    let _events = event::fake();
    let _http = client::fake().with("*", client::response().status(503).header("Retry-After", "60"));

    // With jitter the delay is at most the strategy's 10 seconds, and Retry-After raises it to 60...
    app.job(pushed(base_webhook().with_jitter(true).respect_retry_after(true)).await)
        .await
        .assert_released_after(60.seconds());
}

/// An app whose `WebhookCallSucceededEvent` and `WebhookCallFailedEvent` listeners fail.
fn app_with_failing_listeners() -> Application {
    common::configure()
        .with_events(|events, _| {
            events.listen(|_: event::Event<WebhookCallSucceededEvent>| async {
                Err::<(), _>(laravel::Error::msg("the succeeded listener failed"))
            });
            events.listen(|_: event::Event<WebhookCallFailedEvent>| async {
                Err::<(), _>(laravel::Error::msg("the failed listener failed"))
            });
        })
        .create()
}

#[laravel::test(app = app_with_failing_listeners)]
async fn a_failing_listener_retries_the_call_with_the_backoff_until_the_tries_run_out(app: Application) {
    for status in [200, 500] {
        let http = client::fake().with("*", status);
        let job = pushed(base_webhook()).await;

        app.job(job.clone()).await.assert_released_after(10.seconds());
        app.job(job.clone())
            .attempt(2)
            .await
            .assert_released_after(100.seconds());
        app.job(job).attempt(3).await.assert_failed();
        http.assert_sent_count(3);
    }
}
