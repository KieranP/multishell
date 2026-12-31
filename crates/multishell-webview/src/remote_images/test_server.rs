use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use multishell_test_support::wait::poll_until_async;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::{RootCertStore, ServerConfig};
use tokio_rustls::{TlsAcceptor, TlsConnector};
use url::Url;

use super::exchange::tls_trusting;

const PATIENCE: Duration = Duration::from_secs(20);
pub(super) const HOST: &str = "images.example";
pub(super) const IMAGE: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>"#;

/// Answers HTTPS on the loopback as `HOST`, by the path asked for: see `reply`.
pub(super) struct TestServer {
    port: u16,
    certificate: CertificateDer<'static>,
    log: Arc<Log>,
    accepting: JoinHandle<()>,
}

#[derive(Default)]
struct Log {
    connections: AtomicUsize,
    requests: Mutex<Vec<String>>,
}

enum End {
    Closed,
    /// As a cut connection looks: no TLS close, so a body running to the end may be short.
    Torn,
    Stalled,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

impl TestServer {
    pub(super) async fn start() -> Self {
        let signed = rcgen::generate_simple_self_signed([HOST.to_owned()]).unwrap();
        let certificate = signed.cert.der().clone();
        let key = PrivatePkcs8KeyDer::from(signed.signing_key.serialize_der());
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key.into())
            .unwrap();
        let tls = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Log::default());
        let written = Arc::clone(&log);
        let accepting = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                written.connections.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(serve(stream, tls.clone(), port, Arc::clone(&written)));
            }
        });
        Self {
            port,
            certificate,
            log,
            accepting,
        }
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    pub(super) fn address(&self, host: &str, path: &str) -> Url {
        Url::parse(&format!("https://{host}:{}{path}", self.port)).unwrap()
    }

    /// Trusts this server's certificate and no other.
    pub(super) fn trusted_tls(&self) -> TlsConnector {
        let mut roots = RootCertStore::empty();
        roots.add(self.certificate.clone()).unwrap();
        tls_trusting(roots).unwrap()
    }

    pub(super) fn connection_count(&self) -> usize {
        self.log.connections.load(Ordering::SeqCst)
    }

    pub(super) fn requests(&self) -> Vec<String> {
        self.log.requests.lock().unwrap().clone()
    }

    pub(super) async fn requested(&self, count: usize) {
        let came = poll_until_async(PATIENCE, || self.requests().len() >= count).await;
        assert!(came, "{count} requests never came: {:?}", self.requests());
    }
}

async fn serve(stream: TcpStream, tls: TlsAcceptor, port: u16, log: Arc<Log>) {
    let Ok(mut stream) = tls.accept(stream).await else {
        return;
    };
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        match stream.read_u8().await {
            Ok(byte) => request.push(byte),
            Err(_) => return,
        }
    }
    let request = String::from_utf8(request).unwrap();
    let path = request.split(' ').nth(1).unwrap().to_owned();
    log.requests.lock().unwrap().push(request);
    let (bytes, end) = reply(&path, port);
    let _ = stream.write_all(&bytes).await;
    let _ = stream.flush().await;
    match end {
        End::Closed => {
            let _ = stream.shutdown().await;
        }
        End::Torn => {}
        End::Stalled => {
            let _ = stream.read_u8().await;
        }
    }
}

fn reply(path: &str, port: u16) -> (Vec<u8>, End) {
    let moved_to = |location: &str| {
        let head = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\n\r\n");
        (head.into_bytes(), End::Closed)
    };
    let (kind, count) = match path[1..].split_once('/') {
        Some((kind, count)) => (kind, count.parse().unwrap()),
        None => (&path[1..], 0),
    };
    let body = vec![b'x'; count];
    let sized = format!("Content-Length: {count}");
    let chunks = [
        format!("{:x};name=value\r\n", count).as_bytes(),
        &body,
        b"\r\n0\r\n\r\n",
    ]
    .concat();
    match kind {
        "hops" if count > 1 => moved_to(&format!("{}", count - 1)),
        "hops" => moved_to("../badge.svg"),
        "plain" => moved_to(&format!("http://{HOST}:{port}/badge.svg")),
        "inner-name" => moved_to(&format!("https://inner.example:{port}/badge.svg")),
        "inner-address" => moved_to(&format!("//127.0.0.2:{port}/badge.svg")),
        "nowhere" => (b"HTTP/1.1 302 Found\r\n\r\n".to_vec(), End::Closed),
        "page" => (with_head("200 OK", "text/html", "", b"<p>"), End::Closed),
        "missing" => (
            with_head("404 Not Found", "image/png", "", b"png"),
            End::Closed,
        ),
        "untyped" => (b"HTTP/1.1 200 OK\r\n\r\npng".to_vec(), End::Closed),
        "garbage" => (b"garbage\r\n\r\n".to_vec(), End::Closed),
        "cut" => (image("Content-Length: 10", b"png"), End::Closed),
        "torn" => (image("", b"png"), End::Torn),
        "bad-chunk" => (
            image("Transfer-Encoding: chunked", b"zz\r\nabc"),
            End::Closed,
        ),
        "stalled" => (image("Content-Length: 10", b"png"), End::Stalled),
        "sized" => (image(&sized, &body), End::Closed),
        "kept-open" => (image(&sized, &body), End::Stalled),
        "closed" => (image("", &body), End::Closed),
        "chunked" => (image("Transfer-Encoding: chunked", &chunks), End::Closed),
        "hinted" => {
            let hint = b"HTTP/1.1 103 Early Hints\r\nLink: </a.css>\r\n\r\n";
            (
                [hint.as_slice(), &image(&sized, &body)].concat(),
                End::Closed,
            )
        }
        _ => (
            image(&format!("Content-Length: {}", IMAGE.len()), IMAGE),
            End::Closed,
        ),
    }
}

fn image(header: &str, body: &[u8]) -> Vec<u8> {
    with_head("200 OK", "Image/SVG+xml; charset=utf-8", header, body)
}

fn with_head(status: &str, content_type: &str, header: &str, body: &[u8]) -> Vec<u8> {
    let separator = if header.is_empty() { "" } else { "\r\n" };
    let head =
        format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}{separator}{header}\r\n\r\n");
    [head.as_bytes(), body].concat()
}
