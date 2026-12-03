//! JSON-RPC over HTTP(S), with requests sent through reqwest.
//!
//! jsonrpsee serializes calls, applies the size limits and request timeout,
//! and decodes responses. reqwest sends each request and owns TLS, so
//! jsonrpsee's own rustls stack is not built.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use http_body_util::BodyExt as _;
use jsonrpsee::core::client::Error;
use jsonrpsee::core::http_helpers::HttpError;
use jsonrpsee_http_client::transport;
use jsonrpsee_http_client::{HttpRequest, HttpResponse, RpcLogger, RpcService};
use tower::{Layer, Service, ServiceBuilder};

pub use jsonrpsee_http_client::HeaderMap;

/// JSON-RPC client over HTTP or HTTPS. Build one with [`HttpClientBuilder`].
pub type HttpClient = jsonrpsee_http_client::HttpClient<RpcLogger<RpcService<ReqwestService>>>;

/// Configures an [`HttpClient`].
///
/// Connection settings such as proxies, TLS roots and connect timeouts belong
/// to the reqwest client; see [`HttpClientBuilder::set_reqwest_client`].
#[derive(Clone, Debug, Default)]
pub struct HttpClientBuilder {
    inner: jsonrpsee_http_client::HttpClientBuilder,
    client: Option<reqwest::Client>,
}

impl HttpClientBuilder {
    /// A builder with 10 MiB request and response limits and a 60 second
    /// request timeout.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the maximum request body size in bytes.
    #[must_use]
    pub fn max_request_size(mut self, size: u32) -> Self {
        self.inner = self.inner.max_request_size(size);
        self
    }

    /// Set the maximum response body size in bytes.
    #[must_use]
    pub fn max_response_size(mut self, size: u32) -> Self {
        self.inner = self.inner.max_response_size(size);
        self
    }

    /// Set how long a call may take, including its response body.
    #[must_use]
    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.request_timeout(timeout);
        self
    }

    /// Send these headers with every request.
    #[must_use]
    pub fn set_headers(mut self, headers: HeaderMap) -> Self {
        self.inner = self.inner.set_headers(headers);
        self
    }

    /// Send requests with `client`. Without one, the builder makes a client
    /// that uses the operating system's trust store, no proxy, and follows no
    /// redirects, so a JSON-RPC POST is never replayed elsewhere. A
    /// replacement client should keep redirects off.
    #[must_use]
    pub fn set_reqwest_client(mut self, client: reqwest::Client) -> Self {
        self.client = Some(client);
        self
    }

    /// Build a client for an `http` or `https` target. This does not connect.
    pub fn build(self, target: impl AsRef<str>) -> Result<HttpClient, Error> {
        let url_error = |message: String| Error::Transport(transport::Error::Url(message).into());
        let mut url = reqwest::Url::parse(target.as_ref())
            .map_err(|error| url_error(format!("Invalid URL: {error}")))?;

        // Built without TLS, jsonrpsee accepts only `http` targets, so it is given the
        // target with that scheme. It still validates the target and turns a password
        // into an Authorization header, but its own HTTP backend is never used:
        // `ReqwestLayer` replaces it and sends every request to `url`.
        let mut jsonrpsee_target = url.clone();
        match url.scheme() {
            "http" => {}
            "https" => jsonrpsee_target
                .set_scheme("http")
                .expect("bug: https and http are both special schemes"),
            _ => {
                return Err(url_error(
                    "URL scheme not supported, expects 'http' or 'https'".into(),
                ));
            }
        }
        // Request the URL jsonrpsee would: no fragment, and credentials only in its
        // Authorization header.
        url.set_fragment(None);
        let _ = url.set_password(None);
        let _ = url.set_username("");

        let client = match self.client {
            Some(client) => client,
            None => reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .build()
                .map_err(|error| Error::Transport(error.into()))?,
        };
        self.inner
            .set_http_middleware(ServiceBuilder::new().layer(ReqwestLayer { client, url }))
            .build(jsonrpsee_target.as_str())
    }
}

#[derive(Clone, Debug)]
struct ReqwestLayer {
    client: reqwest::Client,
    url: reqwest::Url,
}

impl<S> Layer<S> for ReqwestLayer {
    type Service = ReqwestService;

    fn layer(&self, _inner: S) -> Self::Service {
        ReqwestService {
            client: self.client.clone(),
            url: self.url.clone(),
        }
    }
}

/// Sends the HTTP requests of an [`HttpClient`] through reqwest.
#[derive(Clone, Debug)]
pub struct ReqwestService {
    client: reqwest::Client,
    url: reqwest::Url,
}

impl Service<HttpRequest> for ReqwestService {
    type Response = HttpResponse<reqwest::Body>;
    type Error = transport::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: HttpRequest) -> Self::Future {
        let client = self.client.clone();
        let url = self.url.clone();
        Box::pin(async move {
            let (parts, body) = request.into_parts();
            let body = body
                .collect()
                .await
                .map_err(|_| transport_error("failed to prepare outbound HTTP request"))?
                .to_bytes();
            let response = client
                .request(parts.method, url)
                .headers(parts.headers)
                .body(body)
                .send()
                .await
                .map_err(|error| transport_error(request_error_message(&error)))?;
            Ok(response.into())
        })
    }
}

// reqwest errors can name the target or proxy URL, credentials included, so
// report only their kind.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct SanitizedTransportError(&'static str);

fn transport_error(message: &'static str) -> transport::Error {
    transport::Error::Http(HttpError::Stream(Box::new(SanitizedTransportError(
        message,
    ))))
}

fn request_error_message(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "outbound HTTP request timed out"
    } else if error.is_connect() {
        "outbound HTTP connection failed"
    } else if error.is_request() {
        "outbound HTTP request failed"
    } else {
        "outbound HTTP response failed"
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use jsonrpsee::core::client::ClientT as _;
    use jsonrpsee::rpc_params;

    use super::*;

    #[tokio::test]
    async fn https_target_is_sent_over_tls_to_its_own_address() {
        let (port, first_bytes) = capture_first_bytes();
        let client = HttpClientBuilder::default()
            .request_timeout(Duration::from_secs(10))
            .build(format!("https://127.0.0.1:{port}/rpc"))
            .unwrap();

        let result = client
            .request::<serde_json::Value, _>("getChainTip", rpc_params![])
            .await;

        assert!(result.is_err(), "the listener closes without a handshake");
        let bytes = first_bytes.join().unwrap();
        // 0x16 opens a TLS handshake record; plain HTTP would start with "POST".
        assert_eq!(
            bytes.first(),
            Some(&0x16),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }

    #[tokio::test]
    async fn credentials_are_sent_only_as_an_authorization_header() {
        let (port, first_bytes) = capture_first_bytes();
        let client = HttpClientBuilder::default()
            .request_timeout(Duration::from_secs(10))
            .build(format!("http://user:secret@127.0.0.1:{port}/rpc#fragment"))
            .unwrap();

        let _ = client
            .request::<serde_json::Value, _>("getChainTip", rpc_params![])
            .await;

        let request = String::from_utf8(first_bytes.join().unwrap())
            .unwrap()
            .to_ascii_lowercase();
        assert!(request.starts_with("post /rpc http/1.1\r\n"), "{request}");
        // base64("user:secret")
        assert_eq!(
            request
                .matches("\r\nauthorization: basic dxnlcjpzzwnyzxq=\r\n")
                .count(),
            1,
            "{request}"
        );
        assert_eq!(
            request.matches("\r\nauthorization:").count(),
            1,
            "{request}"
        );
    }

    /// Accept one connection and return what the client sends before the
    /// listener closes it: a TLS record header or a request's head.
    fn capture_first_bytes() -> (u16, JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                bytes.extend_from_slice(&buffer[..read]);
                if read == 0
                    || bytes.first() == Some(&0x16)
                    || bytes.windows(4).any(|window| window == b"\r\n\r\n")
                {
                    return bytes;
                }
            }
        });
        (port, handle)
    }

    #[test]
    fn unsupported_and_invalid_targets_are_url_errors() {
        for target in ["ws://127.0.0.1:1", "not a url"] {
            let error = HttpClientBuilder::default().build(target).unwrap_err();
            assert!(
                matches!(&error, Error::Transport(source)
                    if source.downcast_ref::<transport::Error>().is_some_and(|e| matches!(e, transport::Error::Url(_)))),
                "{target}: {error:?}"
            );
        }
    }
}
