//! The service provider: `WebhookServerServiceProvider`.

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Registers the `webhook-server` configuration ([`WebhookServerConfig`](crate::WebhookServerConfig)).
/// The [`CallWebhookJob`](crate::CallWebhookJob) is registered with the queue by its `#[job]`.
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_webhook_server::WebhookServerServiceProvider);
///     })
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct WebhookServerServiceProvider;

impl ServiceProvider for WebhookServerServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, _app: &mut Registrar) {}
}
