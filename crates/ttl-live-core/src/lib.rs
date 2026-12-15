//! One transport loop for native and mobile frontends. No FFI or signer engine.
use std::{future::Future, pin::Pin, time::Duration};
use tokio::sync::watch;
mod buffered;
pub use buffered::run_buffered;
use ttl_live_events::EventBatch;
use ttl_live_ws::{ConnectConfig, LiveConnection, ReconnectPolicy};
use ttl_sign_core::{CookieJar, DirectSocketParams, Preset};

/// Why signing failed, without leaking engine internals to the loop.
///
/// `AuthExpired` is the one distinction the reconnect policy acts on: the
/// signer or cookie deadline established the current identity dead, so a guest
/// identity may be refreshed once. Everything else is terminal as before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignError {
    /// The identity behind this signature is expired or rejected as such.
    AuthExpired,
    /// Any other signing failure, with its (already redacted) message.
    Other(String),
}

pub type SignFuture<'a> = Pin<Box<dyn Future<Output = Result<String, SignError>> + Send + 'a>>;

/// A replacement identity handed back by a refresh hook: the jar to open with
/// and, when the mint produced one, its stable `device_id`.
#[derive(Clone, Debug)]
pub struct RefreshedIdentity {
    pub cookies: CookieJar,
    pub device_id: Option<String>,
}

pub type RefreshFuture<'a> = Pin<Box<dyn Future<Output = Option<RefreshedIdentity>> + Send + 'a>>;

/// A warm signer handle; implementations own their engine and redact failures.
pub trait SocketSigner {
    fn sign<'a>(&'a self, url: &'a str) -> SignFuture<'a>;
    /// Whether this signer speaks for a refreshable guest identity.
    ///
    /// Defaults to `false` (authenticated, terminal on expiry) so existing
    /// implementors keep their behaviour until they wire a real refresh.
    fn is_guest(&self) -> bool {
        false
    }
    /// Mint a fresh guest identity, when the signer owns one.
    ///
    /// The default is a no-op (`None`): expiry stays terminal. Implementors
    /// with a bootstrap path override this plus [`SocketSigner::is_guest`];
    /// the run loop calls it at most once per identity generation.
    fn refresh_identity<'a>(&'a self) -> RefreshFuture<'a> {
        Box::pin(async { None })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Offline,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Signer,
    Socket,
    HandshakeClosed,
    Timeout,
    Decode,
    Backpressure,
    Protocol,
    Auth(u16),
    SocketStatus(u16),
}
/// Inline sinks must return promptly; use `run_buffered` for blocking consumers.
pub trait LiveSink {
    fn on_state(&self, state: State, detail: &str);
    fn on_error(&self, error: Error, retryable: bool);
    fn on_batch(&self, batch: EventBatch);
    /// Optional bounded-cardinality observability; default implementations do no work.
    fn on_decode_duration(&self, _duration: Duration) {}
    fn on_ack_duration(&self, _duration: Duration) {}
}
/// Resolves immediately even if cancellation was signaled before this future.
pub async fn cancelled(stop: &mut watch::Receiver<bool>) {
    if *stop.borrow() {
        return;
    }
    while stop.changed().await.is_ok() {
        if *stop.borrow() {
            return;
        }
    }
}
/// The `device_id` for one identity generation, resolved once.
///
/// This is the same extraction guest bootstrap performs (`tt_webid_v2`, then
/// `tt_webid`): the `device_id` discovery mints travels inside the jar, so a
/// caller that bootstraps via `GuestIdentity` feeds it to the loop simply by
/// passing its cookies. With neither cookie present, mint one random id —
/// once per generation, never per reconnect.
fn device_id_for(cookies: &CookieJar) -> String {
    cookies
        .get("tt_webid_v2")
        .filter(|value| !value.is_empty())
        .or_else(|| cookies.get("tt_webid").filter(|value| !value.is_empty()))
        .map(str::to_owned)
        .unwrap_or_else(ttl_sign_core::params::random_device_id)
}

fn socket_params(room: &str, device_id: &str) -> DirectSocketParams {
    DirectSocketParams::with_device_id(room, device_id)
}

#[derive(Debug, PartialEq, Eq)]
enum RefreshOutcome {
    /// A fresh identity was adopted; retry without spending retry budget.
    Refreshed,
    /// Authenticated signer, hook unavailable, or already refreshed once.
    Unavailable,
    /// Cancellation arrived while refreshing.
    Stopped,
}

/// Refresh-once gate for explicit expiry signals, at most
/// one hook call per identity generation (reset on the next successful open),
/// and only for a signer that declares itself a guest.
async fn try_refresh(
    signer: &impl SocketSigner,
    already_refreshed: bool,
    cookies: &mut CookieJar,
    device_id: &mut String,
    params: &mut DirectSocketParams,
    room: &str,
    stop: &mut watch::Receiver<bool>,
) -> RefreshOutcome {
    if already_refreshed || cookies.is_authenticated() || !signer.is_guest() {
        return RefreshOutcome::Unavailable;
    }
    let refreshed = tokio::select! {
        biased;
        _ = cancelled(stop) => return RefreshOutcome::Stopped,
        fresh = signer.refresh_identity() => fresh,
    };
    let Some(fresh) = refreshed else {
        return RefreshOutcome::Unavailable;
    };
    if !fresh.cookies.has_required_for_ws() || fresh.cookies.is_authenticated() {
        return RefreshOutcome::Unavailable;
    }
    let fresh_device_id = fresh
        .device_id
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| device_id_for(&fresh.cookies));
    *cookies = fresh.cookies;
    *device_id = fresh_device_id;
    *params = socket_params(room, device_id);
    RefreshOutcome::Refreshed
}

/// Run one stream. The caller owns its thread/runtime. `max_retries` excludes
/// the initial connection; the first decoded event resets the failure budget.
pub async fn run(
    signer: &impl SocketSigner,
    cookies: &CookieJar,
    preset: &Preset,
    room: &str,
    max_retries: u32,
    sink: &impl LiveSink,
    mut stop: watch::Receiver<bool>,
) {
    let policy = ReconnectPolicy::default();
    let user_agent = preset.user_agent();
    let config = ConnectConfig::default();
    let mut failures = 0u32;
    let mut reconnecting = false;
    // One identity generation for this run: params (hence `device_id`) are
    // built once here and rebuilt only when a refresh adopts a new identity.
    // A signature is still minted per attempt — only the device rotates never.
    let mut current_cookies = cookies.clone();
    let mut device_id = device_id_for(&current_cookies);
    let mut params = socket_params(room, &device_id);
    let mut refreshed_this_generation = false;
    loop {
        if *stop.borrow() {
            break;
        }
        sink.on_state(
            if reconnecting {
                State::Reconnecting
            } else {
                State::Connecting
            },
            "opening LIVE stream",
        );
        let signed = {
            let sign_url = params.url(preset);
            let sign_outcome = if current_cookies.ttwid_expired() {
                Ok(Err(SignError::AuthExpired))
            } else {
                tokio::select! {
                    biased;
                    _ = cancelled(&mut stop) => break,
                    result = tokio::time::timeout(Duration::from_secs(15), signer.sign(&sign_url)) => result
                }
            };
            match sign_outcome {
                Ok(Ok(url)) => url,
                Ok(Err(SignError::AuthExpired)) => {
                    match try_refresh(
                        signer,
                        refreshed_this_generation,
                        &mut current_cookies,
                        &mut device_id,
                        &mut params,
                        room,
                        &mut stop,
                    )
                    .await
                    {
                        // Retry from the top with the fresh identity; the
                        // failure budget below is not spent on expiry.
                        RefreshOutcome::Refreshed => {
                            refreshed_this_generation = true;
                            continue;
                        }
                        RefreshOutcome::Stopped => break,
                        RefreshOutcome::Unavailable => {
                            sink.on_error(Error::Auth(0), false);
                            sink.on_state(State::Error, "authentication expired");
                            break;
                        }
                    }
                }
                _ => {
                    sink.on_error(Error::Signer, false);
                    sink.on_state(State::Error, "signing failed");
                    break;
                }
            }
        };
        let opened = tokio::select! {
            biased;
            _ = cancelled(&mut stop) => break,
            result = tokio::time::timeout(Duration::from_secs(15), LiveConnection::open_uri(&signed,&current_cookies,&user_agent,"",&config)) => result
        };
        let mut renew_expired_guest = false;
        match opened {
            Ok(Ok(mut connection)) => {
                // A 101 followed by immediate close must consume the retry
                // budget. Only actual event delivery proves the stream recovered.
                let mut delivered = false;
                sink.on_state(State::Connected, "LIVE stream open");
                loop {
                    let message = tokio::select! {
                        biased;
                        _ = cancelled(&mut stop) => {
                            let _ = tokio::time::timeout(Duration::from_millis(500),connection.close()).await;
                            sink.on_state(State::Disconnected,"disconnect requested"); return;
                        },
                        message = connection.next_message() => message,
                    };
                    match message {
                        Some(Ok(message)) => {
                            if connection.last_ack_was_sent() {
                                sink.on_ack_duration(connection.last_ack_duration());
                            }
                            let started = std::time::Instant::now();
                            let decoded = ttl_live_events::decode_batch(&message.payload);
                            sink.on_decode_duration(started.elapsed());
                            match decoded {
                                Ok(batch) => {
                                    if !delivered
                                        && batch
                                            .events
                                            .iter()
                                            .any(|event| !event.method().is_empty())
                                    {
                                        delivered = true;
                                        failures = 0;
                                        refreshed_this_generation = false;
                                    }
                                    sink.on_batch(batch);
                                }
                                Err(_) => sink.on_error(Error::Decode, false),
                            }
                        }
                        Some(Err(ttl_live_ws::WsError::PolicyClosed)) => {
                            sink.on_error(Error::Protocol, false);
                            sink.on_state(State::Error, "server policy refusal");
                            sink.on_state(State::Disconnected, "stream stopped");
                            return;
                        }
                        Some(Err(
                            ttl_live_ws::WsError::HandshakeClosed | ttl_live_ws::WsError::Closed(_),
                        ))
                        | None
                            if !delivered =>
                        {
                            // Expiry during entry follows the single renewal gate
                            // above. Closure alone does not invalidate an identity.
                            renew_expired_guest = current_cookies.ttwid_expired()
                                && !refreshed_this_generation
                                && signer.is_guest()
                                && !current_cookies.is_authenticated();
                            sink.on_error(
                                Error::HandshakeClosed,
                                renew_expired_guest || failures < max_retries,
                            );
                            break;
                        }
                        Some(Err(_)) => {
                            sink.on_error(Error::Socket, failures < max_retries);
                            break;
                        }
                        None => break,
                    }
                }
            }
            Ok(Err(ttl_live_ws::WsError::Blocked200(_))) => {
                sink.on_error(Error::Auth(200), false);
                sink.on_state(State::Error, "handshake refused");
                break;
            }
            Ok(Err(ttl_live_ws::WsError::EmptyCookies)) => {
                sink.on_error(Error::Auth(0), false);
                sink.on_state(State::Error, "session cookies missing");
                break;
            }
            Ok(Err(ttl_live_ws::WsError::HttpStatus(status @ (401 | 403)))) => {
                sink.on_error(Error::Auth(status), false);
                sink.on_state(State::Error, "handshake refused");
                break;
            }
            Ok(Err(ttl_live_ws::WsError::HttpStatus(429))) => {
                sink.on_error(Error::SocketStatus(429), false);
                sink.on_state(State::Error, "rate limited");
                break;
            }
            Ok(Err(ttl_live_ws::WsError::HttpStatus(status))) => {
                sink.on_error(Error::SocketStatus(status), failures < max_retries)
            }
            Ok(Err(ttl_live_ws::WsError::HandshakeClosed)) => {
                sink.on_error(Error::HandshakeClosed, failures < max_retries)
            }
            Ok(Err(_)) => sink.on_error(Error::Socket, failures < max_retries),
            Err(_) => sink.on_error(Error::Timeout, failures < max_retries),
        }
        if renew_expired_guest {
            reconnecting = true;
            continue;
        }
        if failures >= max_retries {
            sink.on_state(State::Error, "reconnect budget exhausted");
            break;
        }
        failures += 1;
        reconnecting = true;
        sink.on_state(State::Reconnecting, "waiting to retry");
        tokio::select! { biased; _ = cancelled(&mut stop) => break, _ = tokio::time::sleep(policy.backoff(failures)) => () }
    }
    sink.on_state(State::Disconnected, "stream stopped");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    };
    use tokio::time::timeout;
    use ttl_sign_core::{DevicePreset, LocationPreset, ScreenPreset};

    fn preset() -> Preset {
        Preset::new(
            DevicePreset::chrome_linux(),
            LocationPreset::us_east(),
            ScreenPreset::FHD,
        )
    }

    #[test]
    fn device_id_comes_from_the_jar_once_per_generation() {
        assert_eq!(
            device_id_for(&CookieJar::parse("ttwid=x; tt_webid_v2=111; tt_webid=222")),
            "111"
        );
        assert_eq!(
            device_id_for(&CookieJar::parse("ttwid=x; tt_webid=222")),
            "222"
        );
        assert_eq!(
            device_id_for(&CookieJar::parse("ttwid=x; tt_webid_v2=; tt_webid=222")),
            "222"
        );
        let minted = device_id_for(&CookieJar::parse("ttwid=x"));
        assert_eq!(minted.len(), 19);
        assert!(minted.chars().all(|c| c.is_ascii_digit()));
        // Params rebuilt from one generation keep the same device on the wire.
        let first = socket_params("42", "111");
        let second = socket_params("42", "111");
        assert_eq!(first.url(&preset()), second.url(&preset()));
        assert!(first.url(&preset()).contains("device_id=111"));
    }

    struct CountingSigner {
        guest: bool,
        sign_calls: Arc<AtomicUsize>,
        refresh_calls: Arc<AtomicUsize>,
        fail_first_sign: bool,
        then_url: String,
    }

    impl SocketSigner for CountingSigner {
        fn sign<'a>(&'a self, _: &'a str) -> SignFuture<'a> {
            let call = self.sign_calls.fetch_add(1, Ordering::SeqCst);
            let url = self.then_url.clone();
            let fail = self.fail_first_sign;
            Box::pin(async move {
                if fail && call == 0 {
                    Err(SignError::AuthExpired)
                } else {
                    Ok(url)
                }
            })
        }
        fn is_guest(&self) -> bool {
            self.guest
        }
        fn refresh_identity<'a>(&'a self) -> RefreshFuture<'a> {
            self.refresh_calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async {
                Some(RefreshedIdentity {
                    cookies: CookieJar::parse("ttwid=fresh"),
                    device_id: Some("7300000000000000001".into()),
                })
            })
        }
    }

    fn counting_signer(guest: bool, fail_first_sign: bool, then_url: &str) -> CountingSigner {
        CountingSigner {
            guest,
            sign_calls: Arc::new(AtomicUsize::new(0)),
            refresh_calls: Arc::new(AtomicUsize::new(0)),
            fail_first_sign,
            then_url: then_url.into(),
        }
    }

    #[tokio::test]
    async fn refresh_runs_once_per_generation_and_only_for_guests() {
        let (_stop_tx, mut stop) = watch::channel(false);
        let signer = counting_signer(true, false, "ws://127.0.0.1:1/?room_id=1");
        let mut cookies = CookieJar::parse("ttwid=stale");
        let mut device_id = "111".to_string();
        let mut params = socket_params("1", &device_id);

        let outcome = try_refresh(
            &signer,
            false,
            &mut cookies,
            &mut device_id,
            &mut params,
            "1",
            &mut stop,
        )
        .await;
        assert_eq!(outcome, RefreshOutcome::Refreshed);
        assert_eq!(cookies.get("ttwid"), Some("fresh"));
        assert_eq!(device_id, "7300000000000000001");
        assert!(params
            .url(&preset())
            .contains("device_id=7300000000000000001"));

        // Second expiry in the same generation: hook is not called again.
        let outcome = try_refresh(
            &signer,
            true,
            &mut cookies,
            &mut device_id,
            &mut params,
            "1",
            &mut stop,
        )
        .await;
        assert_eq!(outcome, RefreshOutcome::Unavailable);
        assert_eq!(signer.refresh_calls.load(Ordering::SeqCst), 1);

        // Authenticated signer: never refreshed, hook untouched.
        let authed = counting_signer(false, false, "ws://127.0.0.1:1/?room_id=1");
        let outcome = try_refresh(
            &authed,
            false,
            &mut cookies,
            &mut device_id,
            &mut params,
            "1",
            &mut stop,
        )
        .await;
        assert_eq!(outcome, RefreshOutcome::Unavailable);
        assert_eq!(authed.refresh_calls.load(Ordering::SeqCst), 0);
    }

    #[derive(Default)]
    struct RecordingSink {
        errors: Arc<Mutex<Vec<Error>>>,
    }
    impl LiveSink for RecordingSink {
        fn on_state(&self, _: State, _: &str) {}
        fn on_error(&self, error: Error, _: bool) {
            self.errors.lock().unwrap().push(error);
        }
        fn on_batch(&self, _: ttl_live_events::EventBatch) {}
    }

    #[tokio::test]
    async fn guest_expiring_during_entry_can_renew_once_without_network_retries() {
        use futures_util::StreamExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let signer = counting_signer(
            true,
            false,
            &format!("ws://{}/?room_id=1", listener.local_addr().unwrap()),
        );
        let mut cookies = CookieJar::parse("ttwid=test");
        let expiry = std::time::SystemTime::now() + Duration::from_millis(500);
        cookies.set_ttwid_expiry(expiry);
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(socket).await.unwrap();
                assert!(ws.next().await.unwrap().unwrap().is_binary());
                if let Ok(left) = expiry.duration_since(std::time::SystemTime::now()) {
                    tokio::time::sleep(left).await;
                }
                ws.close(None).await.unwrap();
            }
        });
        let sink = RecordingSink::default();
        let (_stop, rx) = watch::channel(false);
        timeout(Duration::from_secs(8), async {
            run(&signer, &cookies, &preset(), "1", 0, &sink, rx).await;
            server.await.unwrap();
        })
        .await
        .unwrap();
        assert_eq!(signer.refresh_calls.load(Ordering::SeqCst), 1);
        assert_eq!(signer.sign_calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            *sink.errors.lock().unwrap(),
            vec![Error::HandshakeClosed; 2]
        );
    }

    #[tokio::test]
    async fn repeated_post_enter_closes_cannot_reset_the_retry_budget() {
        use futures_util::StreamExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let signer = counting_signer(
            true,
            true,
            &format!("ws://{}/?room_id=1", listener.local_addr().unwrap()),
        );
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(socket).await.unwrap();
                assert!(ws.next().await.unwrap().unwrap().is_binary());
                ws.close(None).await.unwrap();
            }
        });
        let sink = RecordingSink::default();
        let (_stop, rx) = watch::channel(false);
        timeout(
            Duration::from_secs(8),
            run(
                &signer,
                &CookieJar::parse("ttwid=test"),
                &preset(),
                "1",
                1,
                &sink,
                rx,
            ),
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(signer.refresh_calls.load(Ordering::SeqCst), 1);
        assert_eq!(signer.sign_calls.load(Ordering::SeqCst), 3);
        assert_eq!(
            *sink.errors.lock().unwrap(),
            vec![Error::HandshakeClosed; 2]
        );
    }

    /// Guest signer expiry refreshes exactly once, then the loop retries with
    /// the fresh identity (here: a dead port, so the run ends on socket error
    /// with the retry budget untouched by the refresh).
    #[tokio::test]
    async fn guest_signer_expiry_refreshes_once_then_retries() {
        let signer = counting_signer(true, true, "ws://127.0.0.1:1/?room_id=1");
        let sink = RecordingSink::default();
        let (_stop, rx) = watch::channel(false);
        timeout(
            Duration::from_secs(5),
            run(
                &signer,
                &CookieJar::parse("ttwid=stale"),
                &preset(),
                "1",
                0,
                &sink,
                rx,
            ),
        )
        .await
        .unwrap();
        assert_eq!(signer.refresh_calls.load(Ordering::SeqCst), 1);
        assert_eq!(signer.sign_calls.load(Ordering::SeqCst), 2);
        assert_eq!(*sink.errors.lock().unwrap(), vec![Error::Socket]);
    }

    /// An authenticated signer that reports expiry is terminal auth, with no
    /// refresh attempt at all.
    #[tokio::test]
    async fn authenticated_signer_expiry_is_terminal_auth() {
        let signer = counting_signer(false, true, "ws://127.0.0.1:1/?room_id=1");
        let sink = RecordingSink::default();
        let (_stop, rx) = watch::channel(false);
        timeout(
            Duration::from_secs(5),
            run(
                &signer,
                &CookieJar::parse("sessionid=account; ttwid=stale"),
                &preset(),
                "1",
                5,
                &sink,
                rx,
            ),
        )
        .await
        .unwrap();
        assert_eq!(signer.refresh_calls.load(Ordering::SeqCst), 0);
        assert_eq!(signer.sign_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*sink.errors.lock().unwrap(), vec![Error::Auth(0)]);
    }
}
