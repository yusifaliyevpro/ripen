//! Requests to the npm registry and GitHub.

use std::io::{self, Read};
use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, ResponseExt};

/// Some packages have a history of more than 10 MB.
const MAX_BODY: u64 = 1024 * 1024 * 1024;
/// How long the requests of a scan may take. The agent uses the same TLS setup for all requests with this
/// timeout, and sets it up again for each connection otherwise.
pub const SCAN_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Request<'a> {
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub timeout: Duration,
}

impl<'a> Request<'a> {
    pub fn new(url: &'a str) -> Self {
        Self { url, headers: &[], timeout: Duration::from_secs(60) }
    }
}

pub struct Response {
    pub status: u16,
    /// The address that answered, after all redirects.
    pub url: String,
    /// Identifies this version of the answer.
    pub etag: Option<String>,
    /// Arrives while it is read.
    pub body: Box<dyn Read + Send>,
}

impl Response {
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn bytes(mut self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.body.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    pub fn json<T: DeserializeOwned>(self) -> io::Result<T> {
        Ok(serde_json::from_slice(&self.bytes()?)?)
    }
}

/// Answers requests. Fails when there is no answer at all.
pub trait Http: Send + Sync {
    fn get(&self, request: &Request<'_>) -> io::Result<Response>;

    /// Ask without waiting, for answers that may not be needed in the end.
    fn get_later(&self, url: &str, timeout: Duration) -> Receiver<io::Result<Response>> {
        let (sender, receiver) = channel();
        let _ = sender.send(self.get(&Request { timeout, ..Request::new(url) }));
        receiver
    }
}

impl<F: Fn(&Request<'_>) -> io::Result<Response> + Send + Sync> Http for F {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        self(request)
    }
}

/// The real internet.
pub struct Internet;

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let provider = if cfg!(any(windows, target_os = "macos")) { TlsProvider::NativeTls } else { TlsProvider::Rustls };
    let roots = if provider == TlsProvider::NativeTls { RootCerts::PlatformVerifier } else { RootCerts::WebPki };
    let config = Agent::config_builder()
        .timeout_global(Some(SCAN_TIMEOUT))
        .http_status_as_error(false)
        .user_agent(concat!("ripen/", env!("CARGO_PKG_VERSION")))
        .max_idle_connections_per_host(8)
        // Requests are tiny, and responses are read as they arrive.
        .output_buffer_size(4 * 1024)
        .input_buffer_size(32 * 1024)
        .tls_config(TlsConfig::builder().provider(provider).root_certs(roots).build());
    config.build().into()
});

impl Http for Internet {
    fn get(&self, request: &Request<'_>) -> io::Result<Response> {
        let mut builder = AGENT.get(request.url);
        if request.timeout != SCAN_TIMEOUT {
            builder = builder.config().timeout_global(Some(request.timeout)).build();
        }
        for (name, value) in request.headers {
            builder = builder.header(*name, *value);
        }
        let response = builder.call().map_err(ureq::Error::into_io)?;
        let status = response.status().as_u16();
        let url = response.get_uri().to_string();
        let etag = response.headers().get("etag").and_then(|etag| etag.to_str().ok()).map(str::to_owned);
        let body = Box::new(response.into_body().into_with_config().limit(MAX_BODY).reader());
        Ok(Response { status, url, etag, body })
    }

    fn get_later(&self, url: &str, timeout: Duration) -> Receiver<io::Result<Response>> {
        let (sender, receiver) = channel();
        let url = url.to_owned();
        thread::spawn(move || sender.send(Self.get(&Request { timeout, ..Request::new(&url) })));
        receiver
    }
}

/// Encode a package's name for a URL. Only scoped names have characters that need it.
pub fn encode_name(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len() + 4);
    for byte in name.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => encoded.push(char::from(byte)),
            b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => encoded.push(char::from(byte)),
            _ => encoded += &format!("%{byte:02X}"),
        }
    }
    encoded
}
