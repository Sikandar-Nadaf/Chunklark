//! Only non-secret browser metadata crosses the boundary. Cookie-bearing GETs
//! run inside the browser. The optional callback returns the media bytes.
use anyhow::{Result, bail, ensure};
use reqwest::{
    Url,
    blocking::{Client, RequestBuilder, Response},
    header::LOCATION,
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Headers {
    pub origin: String,
    pub referer: String,
    pub agent: String,
    pub accept: String,
    pub language: String,
}

type Relay = Arc<dyn Fn(&Url, usize) -> Option<Vec<u8>> + Send + Sync>;

#[derive(Default, Clone)]
pub struct Context {
    pub headers: Headers,
    pub relay: Option<Relay>,
}

pub struct Session {
    client: Client,
    source: Url,
    context: Context,
}
impl Session {
    pub fn new(source: Url, context: Context, timeout: Duration) -> Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            client,
            source,
            context,
        })
    }
    fn request(&self, url: &Url) -> RequestBuilder {
        let mut req = self
            .client
            .get(url.clone())
            .header("Cache-Control", "no-cache");
        if self.source.origin() != url.origin() {
            return req;
        }
        let h = &self.context.headers;
        for (key, value) in [
            ("User-Agent", &h.agent),
            ("Accept", &h.accept),
            ("Accept-Language", &h.language),
        ] {
            if !value.is_empty() {
                req = req.header(key, value)
            }
        }
        if !h.origin.is_empty() {
            req = req.header("Origin", &h.origin)
        }
        if !h.referer.is_empty() {
            req = req.header("Referer", &h.referer)
        }
        req
    }
    pub fn get(&self, url: &Url, range: Option<(usize, &str)>) -> Result<Response> {
        self.fetch(url, range.map(|(start, tag)| (start, None, tag)))
    }
    pub(crate) fn bounded(
        &self,
        url: &Url,
        start: usize,
        end: usize,
        tag: &str,
    ) -> Result<Response> {
        self.fetch(url, Some((start, Some(end), tag)))
    }
    fn fetch(&self, url: &Url, range: Option<(usize, Option<usize>, &str)>) -> Result<Response> {
        let mut next = url.clone();
        for _ in 0..10 {
            ensure!(
                matches!(next.scheme(), "http" | "https")
                    && next.username().is_empty()
                    && next.password().is_none(),
                "Invalid media URL"
            );
            let mut req = self.request(&next);
            if let Some((offset, end, tag)) = range {
                let end = end.map(|n| n.to_string()).unwrap_or_default();
                req = req
                    .header("Range", format!("bytes={offset}-{end}"))
                    .header("If-Range", tag);
            }
            let response = req.send().map_err(|e| e.without_url())?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            let Some(location) = response.headers().get(LOCATION) else {
                return Ok(response);
            };
            next = next.join(location.to_str()?)?;
        }
        bail!("Redirect limit reached")
    }
    pub fn browser(&self, url: &Url, limit: usize) -> Option<Vec<u8>> {
        if url.origin() != self.source.origin() {
            return None;
        }
        self.context.relay.as_ref()?(url, limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redirect_to_another_port_drops_browser_headers() {
        let source = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let other = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/video.mp4", source.server_addr())).unwrap();
        let ctx = Context {
            headers: Headers {
                origin: "https://player.example".into(),
                referer: "https://player.example/watch".into(),
                agent: "TestBrowser".into(),
                ..Default::default()
            },
            relay: None,
        };
        let session = Session::new(url.clone(), ctx, Duration::from_secs(3)).unwrap();
        std::thread::scope(|scope| {
            let fetch = scope.spawn(|| session.get(&url, None));
            let first = source
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap();
            assert!(first.headers().iter().any(|h| h.field.equiv("Referer")));
            let location = tiny_http::Header::from_bytes(
                "Location",
                format!("http://{}/target", other.server_addr()),
            )
            .unwrap();
            first
                .respond(tiny_http::Response::empty(302).with_header(location))
                .unwrap();
            let second = other.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
            for name in ["Referer", "Origin", "Cookie", "Authorization", "User-Agent"] {
                assert!(!second.headers().iter().any(|h| h.field.equiv(name)));
            }
            second.respond(tiny_http::Response::empty(200)).unwrap();
            assert_eq!(fetch.join().unwrap().unwrap().status(), 200);
        });
    }
}
