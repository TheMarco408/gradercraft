//! Asking an AI service over HTTP.

use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// The longest answer read.
const LARGEST_REPLY: u64 = 16 * 1024 * 1024;

/// One request: a POST of `body` as JSON, or a GET without one.
pub struct Asked {
    pub url: String,
    /// May hold a key: never shown or logged.
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Value>,
    pub limit: Duration,
}

pub struct Reply {
    pub status: u16,
    /// Null when it is not JSON.
    pub body: Value,
}

/// No reply at all: why, in the system's words.
#[derive(Debug)]
pub struct WebError(pub String);

/// How requests leave this computer, so tests send none.
pub trait Web: Send + Sync {
    fn ask(&self, asked: Asked) -> Result<Reply, WebError>;
}

/// HTTPS for everything GraderCraft asks the network. Redirects are not
/// followed: a key goes to the address the teacher agreed to and no other.
pub(crate) fn https_agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent("GraderCraft")
        .build()
        .into()
}

/// The real network.
pub struct SystemWeb(ureq::Agent);

impl Default for SystemWeb {
    fn default() -> Self {
        Self(https_agent())
    }
}

impl Web for SystemWeb {
    fn ask(&self, asked: Asked) -> Result<Reply, WebError> {
        let failed = |e: ureq::Error| WebError(e.to_string());
        let mut reply = match &asked.body {
            Some(body) => {
                let mut request = self.0.post(&asked.url);
                for (name, value) in &asked.headers {
                    request = request.header(*name, value);
                }
                request
                    .header("content-type", "application/json")
                    .config()
                    .timeout_global(Some(asked.limit))
                    .build()
                    .send(body.to_string())
            }
            None => {
                let mut request = self.0.get(&asked.url);
                for (name, value) in &asked.headers {
                    request = request.header(*name, value);
                }
                request
                    .config()
                    .timeout_global(Some(asked.limit))
                    .build()
                    .call()
            }
        }
        .map_err(failed)?;
        let text = reply
            .body_mut()
            .with_config()
            .limit(LARGEST_REPLY)
            .read_to_string()
            .map_err(failed)?;
        Ok(Reply {
            status: reply.status().as_u16(),
            body: serde_json::from_str(&text).unwrap_or(Value::Null),
        })
    }
}
