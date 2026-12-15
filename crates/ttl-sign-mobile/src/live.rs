//! Mobile compatibility frontend over the shared cancellable LIVE worker.
use crate::{mobile_preset, MobileError, MobileSigner, Product};
use std::{
    sync::{Arc, Mutex},
    thread,
};
use tokio::sync::watch;
use ttl_live_core::LiveSink as _;
use ttl_live_events::LiveEvent;
use ttl_sign_core::CookieJar;

/// Callbacks are serialized on a bounded dispatcher thread. Legacy JSON is unchanged.
pub trait LiveSink: Send + 'static {
    fn on_state(&self, kind: &str, detail: &str);
    fn on_event(&self, json: &str);
}
pub fn event_json(event: &LiveEvent) -> String {
    match event {
        LiveEvent::Unknown { method, payload } => {
            serde_json::json!({"type": "unknown", "method": method, "bytes": payload.len()})
                .to_string()
        }
        _ => serde_json::to_string(event).unwrap_or_else(|_| {
            serde_json::json!({"type": "unknown", "method": event.method(), "bytes": 0}).to_string()
        }),
    }
}

pub struct LiveClient {
    stop: watch::Sender<bool>,
    worker: Option<thread::JoinHandle<()>>,
    callback_thread: Arc<Mutex<Option<thread::ThreadId>>>,
}
/// Optional host-owned guest renewal. Supply a jar with a server-provided
/// ttwid deadline via CookieJar::set_ttwid_expiry. No HTTP stack is required.
pub type GuestProvider = Arc<dyn Fn() -> ttl_live_core::RefreshFuture<'static> + Send + Sync>;

struct Renewal {
    provider: GuestProvider,
    bundle: Arc<str>,
    options: serde_json::Value,
}

struct Signer {
    engine: Mutex<Arc<MobileSigner>>,
    renewal: Option<Renewal>,
}

fn live_options(options: &str, cookies: &CookieJar) -> Result<serde_json::Value, MobileError> {
    let mut options: serde_json::Value = serde_json::from_str(options)
        .map_err(|_| MobileError::Options("expected JSON options".into()))?;
    let object = options
        .as_object_mut()
        .ok_or_else(|| MobileError::Options("expected an options object".into()))?;
    object.insert("cookie".into(), cookies.to_cookie_string().into());
    Ok(options)
}

impl ttl_live_core::SocketSigner for Signer {
    fn sign<'a>(&'a self, url: &'a str) -> ttl_live_core::SignFuture<'a> {
        Box::pin(async move {
            let engine = self
                .engine
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            engine
                .sign_async(url, Product::Frontier)
                .await
                .map_err(|_| ttl_live_core::SignError::Other("mobile signing failed".into()))
        })
    }
    fn is_guest(&self) -> bool {
        self.renewal.is_some()
    }
    fn refresh_identity(&self) -> ttl_live_core::RefreshFuture<'_> {
        Box::pin(async move {
            let renewal = self.renewal.as_ref()?;
            let fresh =
                tokio::time::timeout(std::time::Duration::from_secs(15), (renewal.provider)())
                    .await
                    .ok()??;
            if fresh.cookies.is_authenticated() || !fresh.cookies.has_required_for_ws() {
                return None;
            }
            let mut options = renewal.options.clone();
            let object = options.as_object_mut()?;
            for key in ["xmst", "stored_token", "storedToken"] {
                object.remove(key);
            }
            object.insert("cookie".into(), fresh.cookies.to_cookie_string().into());
            let bundle = renewal.bundle.clone();
            let (send, receive) = tokio::sync::oneshot::channel();
            thread::Builder::new()
                .name("ttl-mobile-prepare".into())
                .spawn(move || {
                    let _ = send.send(MobileSigner::new(&bundle, &options.to_string()));
                })
                .ok()?;
            let engine = receive.await.ok()?.ok()?;
            if fresh.cookies.ttwid_expired() {
                return None;
            }
            *self.engine.lock().unwrap_or_else(|e| e.into_inner()) = Arc::new(engine);
            Some(fresh)
        })
    }
}
#[derive(Clone)]
struct Sink {
    inner: Arc<Mutex<Box<dyn LiveSink>>>,
    callback_thread: Arc<Mutex<Option<thread::ThreadId>>>,
}
impl Sink {
    fn mark_callback(&self) {
        *self
            .callback_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(thread::current().id());
    }
}
impl ttl_live_core::LiveSink for Sink {
    fn on_state(&self, state: ttl_live_core::State, detail: &str) {
        use ttl_live_core::State::*;
        self.mark_callback();
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .on_state(
                match state {
                    Disconnected => "closed",
                    Connecting => "connecting",
                    Connected => "open",
                    Reconnecting => "reconnecting",
                    Offline => "offline",
                    Error => "error",
                },
                detail,
            );
    }
    fn on_error(&self, error: ttl_live_core::Error, _retryable: bool) {
        self.mark_callback();
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .on_state(
                if error == ttl_live_core::Error::Decode {
                    "decode_error"
                } else {
                    "error"
                },
                if error == ttl_live_core::Error::HandshakeClosed {
                    "LIVE closed before the first event"
                } else {
                    "LIVE operation failed"
                },
            );
    }
    fn on_batch(&self, batch: ttl_live_events::EventBatch) {
        for event in &batch.events {
            self.mark_callback();
            self.inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .on_event(&event_json(&event.event));
        }
    }
}
impl LiveClient {
    pub fn connect(
        bundle: &str,
        options_json: &str,
        room_id: &str,
        cookie_header: &str,
        sink: impl LiveSink,
    ) -> Result<Self, MobileError> {
        Self::connect_with_retry(bundle, options_json, room_id, cookie_header, 5, sink)
    }
    pub fn connect_with_retry(
        bundle: &str,
        options_json: &str,
        room_id: &str,
        cookie_header: &str,
        max_attempts: u32,
        sink: impl LiveSink,
    ) -> Result<Self, MobileError> {
        Self::start(
            bundle,
            options_json,
            room_id,
            CookieJar::parse(cookie_header),
            max_attempts,
            sink,
            None,
        )
    }

    /// Start a guest-only client whose host can renew its cookie at expiry.
    /// Account sessions and plain JNI headers use connect_with_retry instead.
    pub fn connect_guest(
        bundle: &str,
        options_json: &str,
        room_id: &str,
        cookies: CookieJar,
        max_attempts: u32,
        sink: impl LiveSink,
        provider: GuestProvider,
    ) -> Result<Self, MobileError> {
        if cookies.is_authenticated() {
            return Err(MobileError::Options(
                "guest renewal cannot replace an account session".into(),
            ));
        }
        Self::start(
            bundle,
            options_json,
            room_id,
            cookies,
            max_attempts,
            sink,
            Some(provider),
        )
    }

    fn start(
        bundle: &str,
        options_json: &str,
        room_id: &str,
        cookies: CookieJar,
        max_attempts: u32,
        sink: impl LiveSink,
        provider: Option<GuestProvider>,
    ) -> Result<Self, MobileError> {
        if !cookies.has_required_for_ws() {
            return Err(MobileError::Sign(
                "the handshake requires a nonempty ttwid".into(),
            ));
        }
        let options = live_options(options_json, &cookies)?;
        let engine = MobileSigner::new(bundle, &options.to_string())?;
        let signer = Signer {
            engine: Mutex::new(Arc::new(engine)),
            renewal: provider.map(|provider| Renewal {
                provider,
                bundle: bundle.into(),
                options,
            }),
        };
        let (stop, rx) = watch::channel(false);
        let room = room_id.to_owned();
        let callback_thread = Arc::new(Mutex::new(None));
        let callback_thread_worker = callback_thread.clone();
        let worker = thread::Builder::new()
            .name("ttl-live-mobile".into())
            .spawn(move || {
                let sink = Sink {
                    inner: Arc::new(Mutex::new(Box::new(sink))),
                    callback_thread: callback_thread_worker,
                };
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => {
                        if rt
                            .block_on(ttl_live_core::run_buffered(
                                &signer,
                                &cookies,
                                &mobile_preset(),
                                &room,
                                max_attempts.saturating_sub(1),
                                sink.clone(),
                                rx,
                            ))
                            .is_err()
                        {
                            // If callbacks already ran, the error came from a callback panic.
                            // Do not invoke a failed consumer again. A spawn failure is still
                            // reported through the original sink on this worker.
                            let never_started = sink
                                .callback_thread
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .is_none();
                            if never_started {
                                sink.on_state(
                                    ttl_live_core::State::Error,
                                    "could not start LIVE callback dispatcher",
                                );
                            }
                        }
                    }
                    Err(_) => sink.on_state(ttl_live_core::State::Error, "no async runtime"),
                }
            })
            .map_err(|e| MobileError::Engine(e.to_string()))?;
        Ok(Self {
            stop,
            worker: Some(worker),
            callback_thread,
        })
    }
    pub fn disconnect(mut self) {
        self.stop.send_replace(true);
        if let Some(w) = self.worker.take() {
            if w.thread().id() != thread::current().id()
                && *self
                    .callback_thread
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    != Some(thread::current().id())
            {
                let _ = w.join();
            }
        }
    }
}
impl Drop for LiveClient {
    fn drop(&mut self) {
        self.stop.send_replace(true);
        if let Some(w) = self.worker.take() {
            if w.thread().id() != thread::current().id()
                && *self
                    .callback_thread
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    != Some(thread::current().id())
            {
                let _ = w.join();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ttl_live_events::{ChatEvent, EventUser};

    #[test]
    fn dispatcher_initiated_disconnect_does_not_join_worker_waiting_for_dispatcher() {
        let (stop, _rx) = watch::channel(false);
        let callback_thread = Arc::new(Mutex::new(None));
        let callback_thread_copy = callback_thread.clone();
        let (send_client, receive_client) = std::sync::mpsc::channel::<LiveClient>();
        let (release, wait_for_callback) = std::sync::mpsc::channel();
        let (finished, done) = std::sync::mpsc::channel();
        let dispatcher = thread::spawn(move || {
            *callback_thread_copy.lock().unwrap() = Some(thread::current().id());
            receive_client.recv().unwrap().disconnect();
            finished.send(()).unwrap();
            release.send(()).unwrap();
        });
        let worker = thread::spawn(move || {
            wait_for_callback
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
        });
        send_client
            .send(LiveClient {
                stop,
                worker: Some(worker),
                callback_thread,
            })
            .unwrap();
        done.recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        dispatcher.join().unwrap();
    }

    fn user() -> EventUser {
        EventUser {
            id: 7,
            nickname: "Ay".into(),
            unique_id: "ay".into(),
            sec_uid: String::new(),
            ..EventUser::default()
        }
    }

    #[test]
    fn callback_initiated_disconnect_never_joins_itself() {
        let (stop, rx) = watch::channel(false);
        let (give_client, receive_client) = std::sync::mpsc::sync_channel::<LiveClient>(1);
        let (finished, done) = std::sync::mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            receive_client.recv().unwrap().disconnect();
            finished.send(*rx.borrow()).unwrap();
        });
        give_client
            .send(LiveClient {
                stop,
                worker: Some(worker),
                callback_thread: Arc::new(Mutex::new(None)),
            })
            .unwrap();
        assert!(done
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap());
    }

    #[test]
    fn events_serialize_with_a_type_tag() {
        let json = event_json(&LiveEvent::Chat(ChatEvent {
            user: user(),
            comment: "hello".into(),
            ..Default::default()
        }));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["type"], "chat");
        assert_eq!(value["comment"], "hello");
        assert_eq!(value["user"]["unique_id"], "ay");
        assert_eq!(value["user"]["nickname"], "Ay");
    }

    #[test]
    fn unknown_events_cross_slim_not_as_byte_arrays() {
        let json = event_json(&LiveEvent::Unknown {
            method: "WebcastNewMethod".into(),
            payload: vec![0u8; 4096],
        });
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["type"], "unknown");
        assert_eq!(value["method"], "WebcastNewMethod");
        assert_eq!(value["bytes"], 4096);
        // The 4 KB payload must not ride along as 16 KB of JSON numbers.
        assert!(json.len() < 200, "unknown event too large: {json}");
    }

    #[test]
    fn connect_fails_fast_on_a_bad_bundle_without_a_network() {
        struct Sink;
        impl LiveSink for Sink {
            fn on_state(&self, _kind: &str, _detail: &str) {}
            fn on_event(&self, _json: &str) {}
        }
        let outcome = LiveClient::connect("not javascript", "{}", "1", "ttwid=x", Sink);
        assert!(matches!(outcome, Err(MobileError::Bundle(_))));
    }

    #[test]
    fn connect_refuses_an_empty_cookie_jar_before_touching_the_bundle() {
        struct Sink;
        impl LiveSink for Sink {
            fn on_state(&self, _kind: &str, _detail: &str) {}
            fn on_event(&self, _json: &str) {}
        }
        // The bundle is garbage, but the jar check runs first and wins.
        let outcome = LiveClient::connect("not javascript", "{}", "1", "", Sink);
        assert!(
            matches!(outcome, Err(MobileError::Sign(_))),
            "an empty jar must fail before the bundle is read"
        );
    }
}

#[test]
fn live_signer_and_socket_use_one_cookie_snapshot() {
    let jar = CookieJar::parse("ttwid=active");
    let options = live_options(r#"{"cookie":"ttwid=stale","timeoutMs":1000}"#, &jar).unwrap();
    assert_eq!(options["cookie"], "ttwid=active");
    assert_eq!(options["timeoutMs"], 1000);
    assert!(live_options("[]", &jar).is_err());
}
