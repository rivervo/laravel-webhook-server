//! Signing a webhook: `Signer`.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::WebhookServerConfig;

/// Computes the signature a webhook is sent with, and names its header: `Signer`.
pub trait Signer: fmt::Debug + Send + Sync + 'static {
    /// The name of the header the signature is sent in: `signatureHeaderName`.
    fn signature_header_name(&self) -> String;

    /// The signature of the call: `calculateSignature`.
    fn calculate_signature(&self, webhook_url: &str, body: &str, secret: &str) -> String;
}

/// Signs the body with HMAC-SHA256 and the secret, as lowercase hex: `DefaultSigner`. The header
/// is the config's `signature_header_name` (`Signature`) unless one is given.
///
/// This is the signature `laravel-webhook-client` and spatie/laravel-webhook-client verify.
#[derive(Debug, Clone, Default)]
pub struct DefaultSigner {
    signature_header_name: Option<String>,
}

impl DefaultSigner {
    /// A signer that sends the signature in `signature_header_name`.
    pub fn new(signature_header_name: impl Into<String>) -> Self {
        Self {
            signature_header_name: Some(signature_header_name.into()),
        }
    }
}

impl Signer for DefaultSigner {
    fn signature_header_name(&self) -> String {
        self.signature_header_name.clone().unwrap_or_else(|| {
            laravel::config()
                .section::<WebhookServerConfig>()
                .signature_header_name
                .clone()
        })
    }

    fn calculate_signature(&self, _webhook_url: &str, body: &str, secret: &str) -> String {
        hash_hmac_sha256(body.as_bytes(), secret)
    }
}

/// `hash_hmac('sha256', $body, $secret)`.
pub(crate) fn hash_hmac_sha256(body: &[u8], secret: &str) -> String {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).expect("HMAC takes keys of any length");
    mac.update(body);
    hex::encode(mac.finalize().into_bytes())
}
