use std::time::Duration;

use ttl_sign_core::CookieJar;

const DEFAULT_GUEST_URL: &str = "https://www.tiktok.com/live";

/// Retries after the first attempt for a 200 response that minted no `ttwid`.
/// TikTok answers that intermittently; anything else is a verdict, not a retry.
const MAX_RETRIES: u32 = 2;
const RETRY_BASE_MS: u64 = 250;
const RETRY_CAP_MS: u64 = 2_000;

#[derive(Debug, Clone)]
pub struct GuestIdentity {
    pub cookies: CookieJar,
    pub device_id: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("guest bootstrap transport failed: {0}")]
    Transport(String),
    #[error("TikTok refused guest bootstrap with HTTP {0}")]
    Refused(u16),
    #[error("TikTok returned no usable guest cookies")]
    NoCookies,
}

/// Delay before retry number `retry` (1-based): 250ms, 500ms, … capped at 2s.
fn retry_backoff(retry: u32) -> Duration {
    let shift = retry.saturating_sub(1).min(16);
    let millis = RETRY_BASE_MS
        .checked_shl(shift)
        .unwrap_or(RETRY_CAP_MS)
        .min(RETRY_CAP_MS);
    Duration::from_millis(millis)
}

/// Only HTTP 200 that minted no usable `ttwid` may be retried. A refusal
/// (403/429/…) is terminal: re-asking cannot change it and only invites a ban.
fn is_retryable_bootstrap(status: u16, has_ttwid: bool) -> bool {
    status == 200 && !has_ttwid
}

enum AttemptOutcome {
    Ready(GuestIdentity),
    /// 200 without `ttwid`: the intermittent case the retry exists for.
    Retryable,
    Terminal(IdentityError),
}

/// Bootstrap one reusable anonymous web identity.
///
/// The identity is created once at process startup and passed to both discovery and the warm
/// signer. It is intentionally not persisted by this helper; deployments that want a reusable
/// account/session should supply `TTL_SESSION_COOKIE` or `TTL_SESSION_FILE` instead.
///
/// A 200 response without `ttwid` is retried up to [`MAX_RETRIES`] times with a
/// capped exponential backoff; every other failure (refusal status, transport) is
/// returned as-is on the first attempt.
pub async fn bootstrap_guest_identity(
    user_agent: &str,
    timeout: Duration,
) -> Result<GuestIdentity, IdentityError> {
    let client = reqwest::Client::builder()
        .user_agent(user_agent)
        .timeout(timeout)
        .build()
        .map_err(|error| IdentityError::Transport(error.to_string()))?;
    tokio::time::timeout(timeout, bootstrap_from(&client, DEFAULT_GUEST_URL))
        .await
        .map_err(|_| IdentityError::Transport("guest bootstrap deadline exceeded".into()))?
}

async fn bootstrap_from(
    client: &reqwest::Client,
    url: &str,
) -> Result<GuestIdentity, IdentityError> {
    let mut retries_done = 0u32;
    loop {
        match attempt_once(client, url).await {
            AttemptOutcome::Ready(identity) => return Ok(identity),
            AttemptOutcome::Terminal(error) => return Err(error),
            AttemptOutcome::Retryable => {
                if retries_done >= MAX_RETRIES {
                    return Err(IdentityError::NoCookies);
                }
                retries_done += 1;
                tokio::time::sleep(retry_backoff(retries_done)).await;
            }
        }
    }
}

fn cookie_expiry(line: &str, now: std::time::SystemTime) -> Option<std::time::SystemTime> {
    let mut expires = None;
    let mut max_age = None;
    for attribute in line.split(';').skip(1) {
        let Some((name, value)) = attribute.trim().split_once('=') else {
            continue;
        };
        if name.eq_ignore_ascii_case("Max-Age") {
            if let Ok(age) = value.trim().parse::<i64>() {
                max_age = now.checked_add(Duration::from_secs(age.max(0) as u64));
            }
        } else if name.eq_ignore_ascii_case("Expires") {
            expires = httpdate::parse_http_date(value.trim()).ok();
        }
    }
    max_age.or(expires)
}

async fn attempt_once(client: &reqwest::Client, url: &str) -> AttemptOutcome {
    let mut response = match client
        .get(url)
        .header("accept-language", "en-US,en;q=0.9")
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => return AttemptOutcome::Terminal(IdentityError::Transport(error.to_string())),
    };
    let status = response.status().as_u16();
    let mut cookies = CookieJar::new();
    for value in response.headers().get_all(reqwest::header::SET_COOKIE) {
        let Ok(line) = value.to_str() else { continue };
        let pair = line.split(';').next().unwrap_or_default();
        let Some((name, cookie_value)) = pair.split_once('=') else {
            continue;
        };
        if !name.trim().is_empty() {
            cookies.set(name.trim(), cookie_value.trim());
            if name.trim() == "ttwid" {
                if let Some(deadline) = cookie_expiry(line, std::time::SystemTime::now()) {
                    cookies.set_ttwid_expiry(deadline);
                }
            }
        }
    }
    // Drain a bounded response without buffering executable/HTML content.
    let mut drained = 0usize;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                drained = drained.saturating_add(chunk.len());
                if drained > 2 * 1024 * 1024 {
                    break;
                }
            }
            Ok(None) => break,
            Err(error) => {
                return AttemptOutcome::Terminal(IdentityError::Transport(error.to_string()))
            }
        }
    }

    let has_ttwid = cookies.has_required_for_ws();
    if status != 200 {
        return AttemptOutcome::Terminal(IdentityError::Refused(status));
    }
    if cookies.is_authenticated() {
        return AttemptOutcome::Terminal(IdentityError::NoCookies);
    }
    if is_retryable_bootstrap(status, has_ttwid) {
        return AttemptOutcome::Retryable;
    }

    let device_id = cookies
        .get("tt_webid_v2")
        .or_else(|| cookies.get("tt_webid"))
        .map(str::to_owned);
    AttemptOutcome::Ready(GuestIdentity { cookies, device_id })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn identity_error_does_not_include_cookie_values() {
        let error = IdentityError::NoCookies;
        assert!(!error.to_string().contains("session"));
    }

    #[test]
    fn retry_backoff_doubles_from_250ms_and_caps_at_2s() {
        assert_eq!(retry_backoff(1), Duration::from_millis(250));
        assert_eq!(retry_backoff(2), Duration::from_millis(500));
        assert_eq!(retry_backoff(3), Duration::from_millis(1000));
        assert_eq!(retry_backoff(4), Duration::from_millis(2000));
        assert_eq!(retry_backoff(30), Duration::from_millis(2000));
    }

    #[test]
    fn only_200_without_ttwid_is_retryable() {
        assert!(is_retryable_bootstrap(200, false));
        assert!(!is_retryable_bootstrap(204, false));
        assert!(!is_retryable_bootstrap(200, true));
        assert!(!is_retryable_bootstrap(403, false));
        assert!(!is_retryable_bootstrap(429, false));
        assert!(!is_retryable_bootstrap(500, false));
    }

    /// Serve `responses` to sequential connections on loopback and count them.
    fn serve(responses: Vec<Vec<u8>>) -> (String, Arc<AtomicUsize>, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let server_hits = hits.clone();
        let server = std::thread::spawn(move || {
            for response in responses {
                let (mut socket, _) = listener.accept().unwrap();
                server_hits.fetch_add(1, Ordering::SeqCst);
                let mut request = Vec::new();
                let mut buffer = [0u8; 512];
                while !request.ends_with(b"\r\n\r\n") {
                    let read = socket.read(&mut buffer).unwrap();
                    assert!(read > 0);
                    request.extend_from_slice(&buffer[..read]);
                    assert!(request.len() < 8192);
                }
                socket.write_all(&response).unwrap();
            }
        });
        (format!("http://{address}/live"), hits, server)
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
    }

    /// The documented intermittent case: first 200 mints no `ttwid`, the retry does.
    #[tokio::test]
    async fn bootstrap_retries_200_without_ttwid_then_succeeds() {
        let (url, hits, server) = serve(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            b"HTTP/1.1 200 OK\r\nSet-Cookie: ttwid=guest-1; Path=/\r\nSet-Cookie: tt_webid_v2=7300000000000000001; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        ]);
        let identity = bootstrap_from(&client(), &url).await.unwrap();
        assert_eq!(identity.cookies.get("ttwid"), Some("guest-1"));
        assert_eq!(identity.device_id.as_deref(), Some("7300000000000000001"));
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        server.join().unwrap();
    }

    /// A refusal is a verdict: exactly one request, typed error, no retry sleep.
    #[tokio::test]
    async fn bootstrap_refusal_is_terminal_without_retry() {
        for status in [403u16, 429] {
            let (url, hits, server) = serve(vec![format!(
                "HTTP/1.1 {status} Refused\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .into_bytes()]);
            let error = bootstrap_from(&client(), &url).await.unwrap_err();
            assert!(
                matches!(error, IdentityError::Refused(code) if code == status),
                "{error:?}"
            );
            assert_eq!(hits.load(Ordering::SeqCst), 1);
            server.join().unwrap();
        }
    }

    /// Three bare 200s exhaust the budget and surface as `NoCookies`.
    #[tokio::test]
    async fn bootstrap_gives_up_after_two_retries_without_ttwid() {
        let bare = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
        let (url, hits, server) = serve(vec![bare.clone(), bare.clone(), bare]);
        let error = bootstrap_from(&client(), &url).await.unwrap_err();
        assert!(matches!(error, IdentityError::NoCookies), "{error:?}");
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        server.join().unwrap();
    }
}

#[test]
fn cookie_expiry_obeys_max_age_precedence_and_missing_deadlines() {
    let now = std::time::UNIX_EPOCH;
    let line = "ttwid=x; Max-Age=15; Expires=Wed, 21 Oct 2015 07:28:00 GMT";
    assert_eq!(
        cookie_expiry(line, now),
        Some(now + Duration::from_secs(15))
    );
    assert_eq!(cookie_expiry("ttwid=x; max-age=-1", now), Some(now));
    assert_eq!(cookie_expiry("ttwid=x; Path=/", now), None);
    assert!(cookie_expiry("ttwid=x; Expires=Wed, 21 Oct 2015 07:28:00 GMT", now).unwrap() > now);
}
