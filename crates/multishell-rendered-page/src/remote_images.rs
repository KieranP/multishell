mod exchange;
mod host_resolver;
mod public_address;
#[cfg(test)]
mod test_server;

use std::net::IpAddr;
use std::time::Duration;

use tokio::sync::{OnceCell, Semaphore};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use url::{Host, Url};

use exchange::{Answer, Target};
use host_resolver::HostResolver;

/// A remote image is named under our own scheme, so nothing else a page names over `https:`, a
/// stylesheet's background say, is ever fetched.
pub(crate) const REMOTE_IMAGE_PREFIX: &str = "multishell-remote://";

const REDIRECT_LIMIT: usize = 5;
/// As many as a browser opens to one host: each holds its reply whole.
const CONNECTIONS_AT_ONCE: usize = 6;
/// For one connection, from its start to the reply's end.
const TIME_LIMIT: Duration = Duration::from_secs(20);
/// An image tab's own cap.
const BYTE_LIMIT: usize = 32 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteImage {
    pub bytes: Vec<u8>,
    /// Lowercase and without parameters, `image/svg+xml`.
    pub mime_type: String,
}

#[derive(Debug, thiserror::Error)]
pub enum RemoteImageRefused {
    #[error("the address is not https:")]
    NotHttps,
    #[error("the host has no public address")]
    NoPublicAddress,
    #[error("the host redirected more than {REDIRECT_LIMIT} times")]
    TooManyRedirects,
    #[error("the reply is not an image")]
    NotAnImage,
    #[error("the image is larger than a page draws")]
    TooLarge,
    #[error("the host took too long to answer")]
    TimedOut,
    #[error("no whole reply came: {0}")]
    NoWholeReply(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Fetches a page's remote images over HTTPS, each from a public address alone, so no page can
/// send a request to this machine or its network. Keep one, as its limits are on all it fetches.
pub struct RemoteImages {
    resolver: HostResolver,
    is_allowed: fn(IpAddr) -> bool,
    tls: OnceCell<TlsConnector>,
    connections: Semaphore,
    time_limit: Duration,
    byte_limit: usize,
}

impl Default for RemoteImages {
    fn default() -> Self {
        Self {
            resolver: HostResolver::default(),
            is_allowed: public_address::is_public,
            tls: OnceCell::new(),
            connections: Semaphore::new(CONNECTIONS_AT_ONCE),
            time_limit: TIME_LIMIT,
            byte_limit: BYTE_LIMIT,
        }
    }
}

impl RemoteImages {
    /// `address` as a page names a remote image. Run it on a tokio runtime.
    pub async fn fetch(&self, address: &str) -> Result<RemoteImage, RemoteImageRefused> {
        let rest = address
            .strip_prefix(REMOTE_IMAGE_PREFIX)
            .ok_or(RemoteImageRefused::NotHttps)?;
        let mut asked =
            Url::parse(&format!("https://{rest}")).map_err(|_| RemoteImageRefused::NotHttps)?;
        for _ in 0..=REDIRECT_LIMIT {
            match self.ask(&asked).await? {
                Answer::Image(image) => return Ok(image),
                Answer::MovedTo(next) => asked = next,
            }
        }
        Err(RemoteImageRefused::TooManyRedirects)
    }

    /// One request to the first public address the host has now, every redirect's included.
    async fn ask(&self, url: &Url) -> Result<Answer, RemoteImageRefused> {
        if url.scheme() != "https" {
            return Err(RemoteImageRefused::NotHttps);
        }
        let address = self
            .addresses(url)
            .await
            .into_iter()
            .find(|address| (self.is_allowed)(*address))
            .ok_or(RemoteImageRefused::NoPublicAddress)?;
        let target = Target::new(url, address)?;
        let tls = self.tls.get_or_try_init(exchange::system_tls).await?;
        let _connection = self
            .connections
            .acquire()
            .await
            .map_err(|error| RemoteImageRefused::NoWholeReply(error.into()))?;
        timeout(
            self.time_limit,
            exchange::answer(url, target, tls, self.byte_limit),
        )
        .await
        .map_err(|_| RemoteImageRefused::TimedOut)?
    }

    async fn addresses(&self, url: &Url) -> Vec<IpAddr> {
        match url.host() {
            Some(Host::Domain(name)) if is_multicast_name(name) => Vec::new(),
            Some(Host::Domain(name)) => self.resolver.addresses(name.to_owned()).await,
            Some(Host::Ipv4(address)) => vec![address.into()],
            Some(Host::Ipv6(address)) => vec![address.into()],
            None => Vec::new(),
        }
    }
}

/// Only ever on the local network, and asking for one can raise macOS's Local Network prompt.
fn is_multicast_name(host: &str) -> bool {
    let name = host.strip_suffix('.').unwrap_or(host);
    name == "local" || name.ends_with(".local")
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};

    use super::test_server::{HOST, IMAGE, TestServer};
    use super::*;

    const ALLOWED: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    const REFUSED: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2));
    const SMALL_LIMIT: usize = 64 << 10;

    fn images(server: &TestServer) -> RemoteImages {
        RemoteImages {
            resolver: HostResolver::new(|host| match host {
                "inner.example" => vec![REFUSED],
                _ => vec![REFUSED, ALLOWED],
            }),
            is_allowed: |address| address == ALLOWED,
            tls: OnceCell::new_with(Some(server.trusted_tls())),
            connections: Semaphore::new(CONNECTIONS_AT_ONCE),
            time_limit: Duration::from_secs(10),
            byte_limit: SMALL_LIMIT,
        }
    }

    async fn fetched(server: &TestServer, path: &str) -> Result<RemoteImage, RemoteImageRefused> {
        images(server).fetch(&server.address(HOST, path)).await
    }

    #[tokio::test]
    async fn a_request_carries_the_host_it_was_written_with_and_nothing_about_the_asker() {
        let server = TestServer::start().await;

        let image = fetched(&server, "/badge.svg?size=2&x=%20y#part")
            .await
            .unwrap();

        assert_eq!(image.bytes, IMAGE);
        assert_eq!(image.mime_type, "image/svg+xml");
        let requests = server.requests();
        let mut lines: Vec<&str> = requests[0].trim_end().split("\r\n").collect();
        assert_eq!(lines.remove(0), "GET /badge.svg?size=2&x=%20y HTTP/1.1");
        lines.sort_unstable();
        assert_eq!(
            lines,
            [
                "accept-encoding: identity",
                "accept: image/*",
                "connection: close",
                &format!("host: {HOST}:{}", server.port()),
                "user-agent: Multishell",
            ]
        );
    }

    #[tokio::test]
    async fn a_redirect_over_https_is_followed_five_times_and_no_more() {
        let server = TestServer::start().await;

        assert_eq!(fetched(&server, "/hops/5").await.unwrap().bytes, IMAGE);
        assert_eq!(server.requests().len(), 6);

        let refused = fetched(&server, "/hops/6").await.unwrap_err();
        assert!(matches!(refused, RemoteImageRefused::TooManyRedirects));
        assert_eq!(server.requests().len(), 12);
    }

    #[tokio::test]
    async fn a_redirect_to_plain_http_is_refused_unasked() {
        let server = TestServer::start().await;

        let refused = fetched(&server, "/plain").await.unwrap_err();

        assert!(matches!(refused, RemoteImageRefused::NotHttps));
        assert_eq!(server.connection_count(), 1);
    }

    #[tokio::test]
    async fn a_redirect_to_a_host_or_address_that_is_not_public_is_refused_unasked() {
        let server = TestServer::start().await;

        for path in ["/inner-name", "/inner-address"] {
            let refused = fetched(&server, path).await.unwrap_err();
            assert!(matches!(refused, RemoteImageRefused::NoPublicAddress));
        }
        assert_eq!(server.connection_count(), 2);
    }

    #[tokio::test]
    async fn this_machine_is_never_connected_to_however_it_is_named() {
        let server = TestServer::start().await;
        let images = RemoteImages {
            resolver: HostResolver::new(|_| vec![ALLOWED, REFUSED]),
            is_allowed: RemoteImages::default().is_allowed,
            ..images(&server)
        };

        for host in [
            "127.0.0.1",
            "user@127.0.0.1",
            "2130706433",
            "0x7f.1",
            "[::1]",
            "[::ffff:127.0.0.1]",
            "0.0.0.0",
            "localhost",
            "public.example",
        ] {
            let refused = images
                .fetch(&server.address(host, "/badge.svg"))
                .await
                .unwrap_err();
            assert!(
                matches!(refused, RemoteImageRefused::NoPublicAddress),
                "{host}: {refused}"
            );
        }
        assert_eq!(server.connection_count(), 0);
    }

    #[tokio::test]
    async fn a_host_on_the_local_networks_multicast_names_is_never_looked_up() {
        let server = TestServer::start().await;
        let looked_up = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&looked_up);
        let images = RemoteImages {
            resolver: HostResolver::new(move |host| {
                log.lock().unwrap().push(host.to_owned());
                vec![ALLOWED]
            }),
            ..images(&server)
        };

        for host in [
            "printer.local",
            "Printer.LOCAL.",
            "printer%2Elocal",
            "local",
        ] {
            let refused = images
                .fetch(&server.address(host, "/badge.svg"))
                .await
                .unwrap_err();
            assert!(matches!(refused, RemoteImageRefused::NoPublicAddress));
        }
        assert!(looked_up.lock().unwrap().is_empty());
        let drawn = images.fetch(&server.address(HOST, "/badge.svg")).await;
        assert!(drawn.is_ok());
        assert_eq!(*looked_up.lock().unwrap(), [HOST]);
    }

    #[tokio::test]
    async fn a_certificate_for_another_host_or_from_no_trusted_issuer_is_refused_unasked() {
        let server = TestServer::start().await;
        let other_server = TestServer::start().await;

        let other_host = images(&server)
            .fetch(&server.address("other.example", "/badge.svg"))
            .await;
        let untrusted = images(&other_server)
            .fetch(&server.address(HOST, "/badge.svg"))
            .await;

        for refused in [other_host.unwrap_err(), untrusted.unwrap_err()] {
            assert!(refused.to_string().contains("certificate"), "{refused}");
        }
        assert_eq!(server.connection_count(), 2);
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn only_a_whole_reply_of_an_image_is_drawn() {
        let server = TestServer::start().await;

        for path in ["/page", "/missing", "/untyped", "/nowhere"] {
            let refused = fetched(&server, path).await.unwrap_err();
            assert!(
                matches!(refused, RemoteImageRefused::NotAnImage),
                "{path}: {refused}"
            );
        }
        for path in ["/cut", "/torn", "/bad-chunk", "/garbage"] {
            let refused = fetched(&server, path).await.unwrap_err();
            assert!(
                matches!(refused, RemoteImageRefused::NoWholeReply(_)),
                "{path}: {refused}"
            );
        }
    }

    #[tokio::test]
    async fn a_reply_is_read_whole_however_its_length_is_given() {
        let server = TestServer::start().await;

        for path in [
            "/chunked/300",
            "/closed/300",
            "/hinted/300",
            "/kept-open/300",
        ] {
            let image = fetched(&server, path).await;
            assert_eq!(image.unwrap().bytes, vec![b'x'; 300], "{path}");
        }
    }

    #[tokio::test]
    async fn a_reply_past_the_byte_limit_is_refused() {
        let server = TestServer::start().await;

        for framing in ["sized", "chunked", "closed"] {
            let whole = fetched(&server, &format!("/{framing}/{SMALL_LIMIT}")).await;
            assert_eq!(whole.unwrap().bytes.len(), SMALL_LIMIT, "{framing}");

            let past = fetched(&server, &format!("/{framing}/{}", SMALL_LIMIT + 1)).await;
            assert!(
                matches!(past, Err(RemoteImageRefused::TooLarge)),
                "{framing}"
            );
        }
    }

    #[tokio::test]
    async fn a_reply_cut_off_by_the_time_limit_is_refused() {
        let server = TestServer::start().await;
        let images = RemoteImages {
            time_limit: Duration::from_millis(200),
            ..images(&server)
        };

        let refused = images.fetch(&server.address(HOST, "/stalled")).await;

        assert!(matches!(refused, Err(RemoteImageRefused::TimedOut)));
    }

    #[tokio::test]
    async fn a_fetch_waits_for_a_connection_and_one_given_up_hands_its_own_on() {
        let server = TestServer::start().await;
        let images = Arc::new(RemoteImages {
            connections: Semaphore::new(1),
            ..images(&server)
        });
        let start = |path: &str| {
            let images = Arc::clone(&images);
            let address = server.address(HOST, path);
            tokio::spawn(async move { images.fetch(&address).await })
        };

        let stalled = start("/stalled");
        server.requested(1).await;
        let waiting = start("/badge.svg");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(server.connection_count(), 1);
        stalled.abort();

        assert_eq!(waiting.await.unwrap().unwrap().bytes, IMAGE);
    }

    #[tokio::test]
    async fn an_address_the_page_did_not_name_as_a_remote_image_is_refused() {
        let server = TestServer::start().await;
        let port = server.port();

        for address in [
            format!("https://{HOST}:{port}/badge.svg"),
            format!("http://{HOST}:{port}/badge.svg"),
            format!("{REMOTE_IMAGE_PREFIX}{HOST}:70000/badge.svg"),
            REMOTE_IMAGE_PREFIX.to_owned(),
        ] {
            let refused = images(&server).fetch(&address).await.unwrap_err();
            assert!(
                matches!(refused, RemoteImageRefused::NotHttps),
                "{address}: {refused}"
            );
        }
        assert_eq!(server.connection_count(), 0);
    }
}
