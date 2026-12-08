//! Cover art for the keys and the dial screen.
//!
//! The snapshot has an HTTPS URL, and the host wants a data URL, so fetch each
//! cover once and keep a few recent ones. Failed covers are backed off briefly
//! before retrying.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use log::debug;
use tokio::sync::Mutex;
use url::{Host, Url};

use crate::app::APP;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 8;
const MAX_FAILED: usize = 64;
const MAX_REDIRECTS: usize = 5;
const FAILED_TTL: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(5);

pub struct CoverCache {
    client: reqwest::Client,
    entries: Mutex<Entries>,
    fetching: Mutex<Fetching>,
}

#[derive(Default)]
struct Entries {
    order: VecDeque<String>,
    values: HashMap<String, Arc<String>>,
}

#[derive(Default)]
struct Fetching {
    pending: HashSet<String>,
    failed_order: VecDeque<String>,
    failed: HashMap<String, Instant>,
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    let seg = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg[0] & 0xfe00) == 0xfc00
        || (seg[0] & 0xffc0) == 0xfe80
}

fn is_allowed_cover_url(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match url.host() {
        Some(Host::Domain(domain)) => {
            !domain.eq_ignore_ascii_case("localhost")
                && !domain.to_ascii_lowercase().ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => !is_disallowed_ipv4(ip),
        Some(Host::Ipv6(ip)) => !is_disallowed_ipv6(ip),
        None => false,
    }
}

fn has_matching_magic(content_type: &str, bytes: &[u8]) -> bool {
    match content_type {
        "image/jpeg" | "image/jpg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        _ => false,
    }
}

impl CoverCache {
    pub fn new() -> Self {
        let redirect = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS {
                attempt.error("too many redirects")
            } else if !is_allowed_cover_url(attempt.url()) {
                attempt.error("disallowed cover redirect URL")
            } else {
                attempt.follow()
            }
        });
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(redirect)
            .user_agent("ytm-rs-streamdeck/1.0")
            .build()
            .expect("the cover HTTP client always builds");
        Self {
            client,
            entries: Mutex::new(Entries::default()),
            fetching: Mutex::new(Fetching::default()),
        }
    }

    /// Return a cached data URL, or start one fetch and return `None` for now.
    /// `App::render_all` runs again when the fetch finishes.
    pub async fn get_or_fetch(self: &Arc<Self>, url: &str) -> Option<Arc<String>> {
        if let Some(value) = self.cached(url).await {
            return Some(value);
        }

        {
            let mut fetching = self.fetching.lock().await;
            let now = Instant::now();
            if let Some(&failed_at) = fetching.failed.get(url) {
                if now.duration_since(failed_at) < FAILED_TTL {
                    return None;
                }
                fetching.failed.remove(url);
                fetching.failed_order.retain(|key| key != url);
            }
            if !fetching.pending.insert(url.to_owned()) {
                return None;
            }
        }

        let cache = Arc::clone(self);
        let url = url.to_owned();
        tokio::spawn(async move {
            let value = cache.fetch(&url).await;
            {
                let mut fetching = cache.fetching.lock().await;
                fetching.pending.remove(&url);
                if value.is_none() {
                    let now = Instant::now();
                    let fetching = &mut *fetching;
                    fetching
                        .failed
                        .retain(|_, &mut at| now.duration_since(at) < FAILED_TTL);
                    fetching
                        .failed_order
                        .retain(|key| fetching.failed.contains_key(key));
                    if !fetching.failed.contains_key(&url) {
                        while fetching.failed_order.len() >= MAX_FAILED {
                            if let Some(oldest) = fetching.failed_order.pop_front() {
                                fetching.failed.remove(&oldest);
                            }
                        }
                        fetching.failed_order.push_back(url.clone());
                    }
                    fetching.failed.insert(url.clone(), now);
                }
            }
            if let Some(value) = &value {
                cache.remember(&url, value).await;
            }
            if let Some(app) = APP.get() {
                app.request_render();
            }
        });

        None
    }

    async fn cached(&self, url: &str) -> Option<Arc<String>> {
        let mut entries = self.entries.lock().await;
        let value = entries.values.get(url).cloned()?;
        entries.order.retain(|key| key != url);
        entries.order.push_back(url.to_owned());
        Some(value)
    }

    async fn remember(&self, url: &str, value: &str) {
        let mut entries = self.entries.lock().await;
        entries
            .values
            .insert(url.to_owned(), Arc::new(value.to_owned()));
        entries.order.retain(|key| key != url);
        entries.order.push_back(url.to_owned());
        while entries.order.len() > MAX_ENTRIES {
            if let Some(oldest) = entries.order.pop_front() {
                entries.values.remove(&oldest);
            }
        }
    }

    async fn fetch(&self, url: &str) -> Option<String> {
        let parsed = Url::parse(url).ok()?;
        if !is_allowed_cover_url(&parsed) {
            return None;
        }

        let mut response = match self.client.get(parsed).send().await {
            Ok(response) => response,
            Err(error) => {
                debug!("cover {url}: {error}");
                return None;
            }
        };
        if !response.status().is_success() {
            debug!("cover {url}: HTTP {}", response.status());
            return None;
        }

        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            content_type.as_str(),
            "image/jpeg" | "image/jpg" | "image/png" | "image/webp"
        ) {
            debug!("cover {url}: unsupported content type {content_type:?}");
            return None;
        }

        if let Some(length) = response.content_length()
            && length > MAX_BYTES as u64
        {
            debug!("cover {url}: {length} bytes is too large");
            return None;
        }

        let initial_cap = response
            .content_length()
            .and_then(|n| usize::try_from(n).ok())
            .map(|n| n.min(MAX_BYTES))
            .unwrap_or(0);
        let mut bytes = Vec::with_capacity(initial_cap);
        while let Some(chunk) = match response.chunk().await {
            Ok(chunk) => chunk,
            Err(error) => {
                debug!("cover {url}: {error}");
                return None;
            }
        } {
            if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
                debug!("cover {url}: body exceeds {MAX_BYTES} bytes");
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }

        if bytes.is_empty() || !has_matching_magic(&content_type, &bytes) {
            debug!("cover {url}: empty or mismatched image magic bytes");
            return None;
        }

        Some(format!(
            "data:{content_type};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_keeps_a_bounded_number_of_covers() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let cache = CoverCache::new();
            for index in 0..(MAX_ENTRIES + 3) {
                cache
                    .remember(&format!("https://example.test/{index}"), "data:x")
                    .await;
            }
            let entries = cache.entries.lock().await;
            assert_eq!(entries.values.len(), MAX_ENTRIES);
            assert!(!entries.values.contains_key("https://example.test/0"));
        });
    }

    #[test]
    fn cached_covers_are_moved_to_the_back() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let cache = CoverCache::new();
            cache.remember("a", "data:a").await;
            cache.remember("b", "data:b").await;
            assert_eq!(
                cache.cached("a").await.as_deref().map(String::as_str),
                Some("data:a")
            );
            let entries = cache.entries.lock().await;
            assert_eq!(
                entries.order.iter().cloned().collect::<Vec<_>>(),
                ["b", "a"]
            );
        });
    }

    #[test]
    fn only_public_https_urls_and_matching_image_magic_are_accepted() {
        for bad in [
            "http://example.com/cover.jpg",
            "https://localhost/cover.jpg",
            "https://127.0.0.1/cover.jpg",
            "https://169.254.169.254/latest/meta-data",
            "https://10.0.0.1/cover.jpg",
            "https://[::1]/cover.jpg",
            "https://user:pass@example.com/cover.jpg",
        ] {
            let url = Url::parse(bad).unwrap();
            assert!(!is_allowed_cover_url(&url), "{bad}");
        }
        assert!(is_allowed_cover_url(
            &Url::parse("https://lh3.googleusercontent.com/cover").unwrap()
        ));

        assert!(has_matching_magic("image/jpeg", &[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(has_matching_magic("image/png", b"\x89PNG\r\n\x1a\nrest"));
        assert!(has_matching_magic("image/webp", b"RIFF1234WEBPVP8 "));
        assert!(!has_matching_magic("image/png", b"<svg></svg>"));
        assert!(!has_matching_magic("image/webp", b"RIFF1234XXXX"));
    }
}
