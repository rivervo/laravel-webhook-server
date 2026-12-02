//! A webhook sent by this crate is accepted by `laravel-webhook-client`: the same signature and
//! header on both sides.

mod common;

use laravel::event;
use laravel::http::client;
use laravel::queue::{self, Queueable, job};
use laravel::testing::prelude::*;
use laravel_webhook_client::{
    InvalidWebhookSignatureEvent, ProcessWebhookJob, WebhookCall as ReceivedCall, WebhookClientServiceProvider,
    WebhookConfig, WebhookRoutes,
};
use laravel_webhook_server::{CallWebhookJob, WebhookCall};
use serde_json::json;

#[derive(Queueable)]
pub struct ProcessReceivedWebhook {
    pub webhook_call: ReceivedCall,
}

#[job]
impl ProcessReceivedWebhook {
    async fn handle(self) -> laravel::Result<()> {
        Ok(())
    }
}

impl ProcessWebhookJob for ProcessReceivedWebhook {
    fn new(webhook_call: ReceivedCall) -> Self {
        Self { webhook_call }
    }
}

fn create() -> Application {
    common::configure()
        .with_providers(|providers| {
            providers.add(
                WebhookClientServiceProvider::new().config(
                    WebhookConfig::new("default")
                        .signing_secret("shared-secret")
                        .store_headers(["Signature", "Webhook-Id"])
                        .process_webhook_job::<ProcessReceivedWebhook>(),
                ),
            );
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.webhooks("/incoming-webhooks", "default");
            });
        })
        .refresh_database()
        .create()
}

/// Sends `call` through the HTTP fake, then delivers the recorded request to the receiving route.
async fn deliver(app: &Application, call: WebhookCall) -> laravel::testing::TestResponse {
    let http = client::fake();
    call.url("http://localhost/incoming-webhooks")
        .dispatch_sync()
        .await
        .unwrap();

    let sent = http.sent().remove(0);
    let mut request = app.post("/incoming-webhooks").body(sent.body().to_vec());
    for (name, value) in sent.headers() {
        request = request.header(name.as_str(), value.to_str().unwrap());
    }
    request.await
}

#[laravel::test(app = create)]
async fn a_signed_webhook_is_received_stored_and_queued(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake().except::<CallWebhookJob>();

    let call = WebhookCall::create()
        .use_secret("shared-secret")
        .uuid("delivery-1")
        .payload(json!({ "event": "invoice.paid", "url": "https://example.com/a", "name": "café" }));
    deliver(&app, call)
        .await
        .assert_ok()
        .assert_json(json!({ "message": "ok" }));

    let received = ReceivedCall::query().get().await?;
    assert_eq!(received.len(), 1);
    assert_eq!(
        received[0].payload,
        Some(json!({ "event": "invoice.paid", "url": "https://example.com/a", "name": "café" }))
    );
    assert_eq!(received[0].header("Webhook-Id").as_deref(), Some("delivery-1"));
    jobs.assert_pushed::<ProcessReceivedWebhook>();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_webhook_signed_with_another_secret_is_refused(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake().except::<CallWebhookJob>();
    let events = event::fake().only::<InvalidWebhookSignatureEvent>();

    let call = WebhookCall::create()
        .use_secret("wrong-secret")
        .payload(json!({ "a": 1 }));
    deliver(&app, call).await.assert_status(500);

    assert_eq!(ReceivedCall::query().count().await?, 0);
    jobs.assert_nothing_pushed();
    events.assert_dispatched::<InvalidWebhookSignatureEvent>();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_raw_body_round_trips(app: Application) -> laravel::Result<()> {
    let _jobs = queue::fake().except::<CallWebhookJob>();

    let call = WebhookCall::create()
        .use_secret("shared-secret")
        .send_raw_body(r#"{"raw": true}"#);
    deliver(&app, call).await.assert_ok();

    assert_eq!(
        ReceivedCall::query().get().await?[0].payload,
        Some(json!({ "raw": true }))
    );

    Ok(())
}
