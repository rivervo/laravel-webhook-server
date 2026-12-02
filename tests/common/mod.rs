#![allow(dead_code)]

use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel_webhook_server::{WebhookCall, WebhookServerServiceProvider};
use serde_json::json;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("DATABASE_URL", "sqlite::memory:")])
        .with_providers(|providers| {
            providers.add(WebhookServerServiceProvider);
        })
}

pub fn create() -> Application {
    configure().create()
}

/// `baseWebhook()`.
pub fn base_webhook() -> WebhookCall {
    WebhookCall::create()
        .url("https://example.com/webhooks")
        .use_secret("abc")
        .payload(json!({ "a": 1 }))
}
