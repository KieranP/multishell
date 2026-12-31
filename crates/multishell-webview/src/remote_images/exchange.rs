use std::convert::Infallible;
use std::future::pending;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use http_body_util::{BodyExt, Empty};
use hyper::body::{Body, Bytes, Incoming};
use hyper::client::conn::http1;
use hyper::header::{
    ACCEPT, ACCEPT_ENCODING, CONNECTION, CONTENT_TYPE, HOST, LOCATION, USER_AGENT,
};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rustls_native_certs::CertificateResult;
use tokio::net::TcpStream;
use tokio::task::spawn_blocking;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use url::{Host, Position, Url};

use super::RemoteImageError;
use crate::page_image::TypedImage;

pub(super) enum Answer {
    Image(TypedImage),
    MovedTo(Url),
}

/// The address already checked and the name its certificate must carry.
pub(super) struct Target {
    address: SocketAddr,
    server_name: ServerName<'static>,
}

impl Target {
    pub(super) fn new(url: &Url, address: IpAddr) -> Result<Self, RemoteImageError> {
        let server_name = match url.host() {
            Some(Host::Domain(name)) => {
                ServerName::try_from(name.to_owned()).map_err(no_whole_reply)?
            }
            Some(Host::Ipv4(literal)) => ServerName::from(IpAddr::V4(literal)),
            Some(Host::Ipv6(literal)) => ServerName::from(IpAddr::V6(literal)),
            None => return Err(RemoteImageError::NoPublicAddress),
        };
        let port = url
            .port_or_known_default()
            .ok_or(RemoteImageError::NotHttps)?;
        Ok(Self {
            address: SocketAddr::new(address, port),
            server_name,
        })
    }
}

/// Trusting what the system trusts. rustls checks the chain, as the system's own check may fetch
/// an issuer or a revocation list from any address an untrusted certificate names.
pub(super) async fn system_tls() -> Result<TlsConnector, RemoteImageError> {
    let loaded = spawn_blocking(rustls_native_certs::load_native_certs)
        .await
        .unwrap_or_default();
    tls_trusting(roots_of(loaded)?)
}

/// An error where there is none, as an empty store would be kept and refuse every host.
fn roots_of(loaded: CertificateResult) -> Result<RootCertStore, RemoteImageError> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(loaded.certs);
    if roots.is_empty() {
        let first = loaded.errors.first().map(ToString::to_string);
        return Err(RemoteImageError::NoTrustedIssuer(
            first.unwrap_or_else(|| "none was found".to_owned()),
        ));
    }
    Ok(roots)
}

pub(super) fn tls_trusting(roots: RootCertStore) -> Result<TlsConnector, RemoteImageError> {
    let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(no_whole_reply)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

pub(super) async fn answer(
    url: &Url,
    target: Target,
    tls: &TlsConnector,
    byte_limit: usize,
) -> Result<Answer, RemoteImageError> {
    let request = request(url)?;
    let stream = TcpStream::connect(target.address)
        .await
        .map_err(no_whole_reply)?;
    let stream = tls
        .connect(target.server_name, stream)
        .await
        .map_err(no_whole_reply)?;
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(no_whole_reply)?;
    let reply = async {
        let response = sender.send_request(request).await.map_err(no_whole_reply)?;
        read(url, response, byte_limit).await
    };
    // The connection ends before its reply is read through, so its end decides nothing.
    let drive = async {
        let _ended = connection.await;
        pending::<Infallible>().await
    };
    tokio::select! {
        answer = reply => answer,
        never = drive => match never {},
    }
}

/// No cookie, referrer or language: the host learns the address asked and nothing more.
fn request(url: &Url) -> Result<Request<Empty<Bytes>>, RemoteImageError> {
    let host = url.host_str().unwrap_or_default();
    let host = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    Request::get(&url[Position::BeforePath..Position::AfterQuery])
        .header(HOST, host)
        .header(ACCEPT, "image/*")
        .header(ACCEPT_ENCODING, "identity")
        .header(CONNECTION, "close")
        .header(USER_AGENT, "Multishell")
        .body(Empty::new())
        .map_err(no_whole_reply)
}

async fn read(
    url: &Url,
    response: Response<Incoming>,
    byte_limit: usize,
) -> Result<Answer, RemoteImageError> {
    if let Some(next) = redirect(url, &response) {
        return Ok(Answer::MovedTo(next));
    }
    let mime_type = mime_type(&response).filter(|mime_type| mime_type.starts_with("image/"));
    let (StatusCode::OK, Some(mime_type)) = (response.status(), mime_type) else {
        return Err(RemoteImageError::NotAnImage);
    };
    let bytes = whole_body(response.into_body(), byte_limit).await?;
    Ok(Answer::Image(TypedImage::of_remote(bytes, &mime_type)))
}

fn redirect(asked: &Url, response: &Response<Incoming>) -> Option<Url> {
    let is_redirect = matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308);
    let location = response.headers().get(LOCATION)?.to_str().ok()?;
    is_redirect.then(|| asked.join(location).ok()).flatten()
}

/// Lowercase and without parameters, `image/svg+xml`.
fn mime_type(response: &Response<Incoming>) -> Option<String> {
    let written = response.headers().get(CONTENT_TYPE)?.to_str().ok()?;
    let essence = written.split(';').next()?;
    Some(essence.trim_ascii().to_ascii_lowercase())
}

/// Every byte of the body, an error where it is cut short of its length, chunks or close.
async fn whole_body(mut body: Incoming, limit: usize) -> Result<Vec<u8>, RemoteImageError> {
    let written_length = usize::try_from(body.size_hint().lower()).unwrap_or(usize::MAX);
    if written_length > limit {
        return Err(RemoteImageError::TooLarge);
    }
    let mut bytes = Vec::with_capacity(written_length);
    while let Some(frame) = body.frame().await {
        if let Ok(data) = frame.map_err(no_whole_reply)?.into_data() {
            if data.len() > limit - bytes.len() {
                return Err(RemoteImageError::TooLarge);
            }
            bytes.extend_from_slice(&data);
        }
    }
    Ok(bytes)
}

fn no_whole_reply(error: impl std::error::Error + Send + Sync + 'static) -> RemoteImageError {
    RemoteImageError::NoWholeReply(Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_that_gives_no_root_certificate_is_an_error_naming_why() {
        let mut loaded = CertificateResult::default();
        assert!(roots_of(loaded).is_err());

        loaded = CertificateResult::default();
        loaded.errors.push(rustls_native_certs::Error {
            context: "failed to open the certificate file",
            kind: rustls_native_certs::ErrorKind::Io {
                inner: std::io::Error::other("it is locked"),
                path: "/etc/ssl/cert.pem".into(),
            },
        });
        let refused = roots_of(loaded).unwrap_err().to_string();
        assert!(refused.contains("it is locked"), "{refused}");
    }
}
