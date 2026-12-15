//! Browser-free direct socket tickets for viewer sessions.
//!
//! The headless backend signs the socket URI and returns a `SignedFetch`
//! describing its parameters. It never needs to fetch an HTTP first page.
//! Enable `legacy-im-fetch` only for offline compatibility and research.
//! Signing runs in the caller-supplied `UrlSigner`.

use std::time::Duration;

use ttl_live_discovery::{SigningProduct, UrlSigner};
#[cfg(feature = "legacy-im-fetch")]
use ttl_sign_core::params::FetchParams;
use ttl_sign_core::params::{random_device_id, DirectSocketParams};
use ttl_sign_core::proto::FetchResult;
use ttl_sign_core::{
    BackendFuture, ClientIdentity, CookieJar, Preset, RejectReason, SignError, SignOutcome,
    SignedFetch, SignerBackend, TransportRequest, WS_REUSE_PATH,
};

/// Timeout for the optional legacy HTTP request.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Which `sup_ws_ds_opt` values to try, in order.
///
/// Which one the service honours varies between rooms and over time — both the WebView and this
/// backend see the same variation — so a single value would fail intermittently for no reason the
/// caller could act on.
#[cfg(feature = "legacy-im-fetch")]
const WS_DS_OPTIONS: [u8; 2] = [1, 0];

pub struct HeadlessConfig {
    pub preset: Preset,
    /// Viewer cookies for a guest or configured account.
    pub session: CookieJar,
    pub timeout: Duration,
}

impl HeadlessConfig {
    pub fn new(preset: Preset, session: CookieJar) -> Self {
        Self {
            preset,
            session,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// Signs and issues the transport request without a browser.
pub struct HeadlessBackend {
    #[cfg(feature = "legacy-im-fetch")]
    http: reqwest::Client,
    signer: Box<dyn UrlSigner>,
    preset: Preset,
    session: CookieJar,
    /// One `device_id` for this backend's whole identity lifetime.
    ///
    /// Minted once here (preferring the jar's `tt_webid_v2`, then `tt_webid`,
    /// else random) and reused on every signed socket, so reconnects through
    /// this backend keep presenting the same browser instead of a new one
    /// per attempt.
    device_id: String,
}

impl HeadlessBackend {
    pub fn new(config: HeadlessConfig, signer: Box<dyn UrlSigner>) -> Result<Self, SignError> {
        #[cfg(feature = "legacy-im-fetch")]
        let http = reqwest::Client::builder()
            .user_agent(config.preset.user_agent())
            .timeout(config.timeout)
            .build()
            .map_err(|error| SignError::BackendUnavailable(error.to_string()))?;
        let device_id = config
            .session
            .get("tt_webid_v2")
            .filter(|value| !value.is_empty())
            .or_else(|| {
                config
                    .session
                    .get("tt_webid")
                    .filter(|value| !value.is_empty())
            })
            .map(str::to_owned)
            .unwrap_or_else(random_device_id);
        Ok(Self {
            #[cfg(feature = "legacy-im-fetch")]
            http,
            signer,
            preset: config.preset,
            session: config.session,
            device_id,
        })
    }

    /// Whether this identity carries an account marker.
    pub fn is_authenticated(&self) -> bool {
        self.session.is_authenticated()
    }

    /// Issue the legacy `/webcast/im/fetch/` request, trying both `sup_ws_ds_opt` values.
    ///
    /// **Not the transport.** It is kept because it is the only Rust statement of that request's
    /// shape, and because the shape is not settled history: on 2026-08-18 one signed attempt was
    /// answered with 120,290 bytes and a real `push_server`, and the next two with 403
    /// (`fixtures/research/bisect-ledger.json`). A caller wanting to reproduce that must configure
    /// its signer with a product this route accepts — [`TRANSPORT_PRODUCT`] is the socket's, and
    /// signs the wrong thing here.
    #[cfg(feature = "legacy-im-fetch")]
    pub async fn im_fetch(&self, room_id: &str) -> SignOutcome {
        let mut last = SignOutcome::Rejected(RejectReason::EmptyBody);
        for option in WS_DS_OPTIONS {
            match self.attempt(room_id, option).await {
                outcome @ SignOutcome::Ok(_) => return outcome,
                // Only an empty body is worth retrying under the other option; a transport error or
                // a real refusal will not change.
                SignOutcome::Rejected(RejectReason::EmptyBody) => {
                    tracing::debug!(
                        room_id,
                        sup_ws_ds_opt = option,
                        "empty transport response; trying the other option"
                    );
                    last = SignOutcome::Rejected(RejectReason::EmptyBody);
                }
                other => return other,
            }
        }
        last
    }

    #[cfg(feature = "legacy-im-fetch")]
    async fn attempt(&self, room_id: &str, sup_ws_ds_opt: u8) -> SignOutcome {
        let mut params = FetchParams::new(room_id);
        params.sup_ws_ds_opt = sup_ws_ds_opt;
        let unsigned = params.url(&self.preset);

        let signed = match self.signer.sign(&unsigned).await {
            Ok(signed) => signed,
            Err(error) => {
                return SignOutcome::Transport(SignError::BackendUnavailable(error.to_string()))
            }
        };

        let mut request = self
            .http
            .get(&signed)
            .header("referer", "https://www.tiktok.com/")
            .header("origin", "https://www.tiktok.com");
        let cookie = self.session.to_cookie_string();
        if !cookie.is_empty() {
            request = request.header("cookie", cookie);
        }

        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => return SignOutcome::Transport(SignError::Transport(error.to_string())),
        };
        let status = response.status().as_u16();
        let body = match read_fetch_body(response, 16 * 1024 * 1024).await {
            Ok(bytes) => bytes,
            Err(error) => return SignOutcome::Transport(error),
        };

        build_outcome(status, &signed, body, self.session.clone(), &self.preset)
    }
}

#[cfg(feature = "legacy-im-fetch")]
async fn read_fetch_body(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, SignError> {
    let too_large =
        || SignError::Transport(format!("initial fetch response exceeds {limit} bytes"));
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| SignError::Transport(e.to_string()))?
    {
        if chunk.len() > limit.saturating_sub(body.len()) {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Heartbeat the synthesized result advertises, matching the query it was built from.
const HEARTBEAT_DURATION_MS: u64 = 10_000;

/// A cursor a client can start from.
///
/// `tiktok-live-connector` refuses a result whose cursor is empty, and the socket does not need a
/// real one: the server sends the current state after `im_enter_room`. The player's own cold start
/// sends `0` for the same reason.
const COLD_START_CURSOR: &str = "0";

impl HeadlessBackend {
    /// Build and sign the socket URL, and describe it the way a client expects.
    ///
    /// This is the transport. Nothing is sent here: the URL *is* the product, and the client opens
    /// it. That is what the player does — with `wsDirect` on it builds the socket URL itself and
    /// signs it using its configured SDK profile, rather than asking `/webcast/im/fetch/`
    /// for a `push_server`. Both measured WebSocket signing profiles are supported.
    ///
    /// The result is packed into TikTok's own `ProtoMessageFetchResult` shape because that is the
    /// contract every client of this server already speaks: `push_server` carries the host and path,
    /// and `route_params` every query parameter including the signature.
    ///
    /// Clients rebuild the query from that map rather than sending our bytes — `URLSearchParams`
    /// reorders it, re-encodes the spaces, and collapses the duplicated `version_code`. Measured on
    /// 2026-08-18: the socket accepts the rebuilt query and pushes frames, so the verifier is not
    /// byte-exact. That is what makes this shape safe to hand out.
    async fn direct_socket(&self, room_id: &str) -> SignOutcome {
        let params = DirectSocketParams::with_device_id(room_id, self.device_id.clone());
        let unsigned = params.url(&self.preset);

        let signed = match self.signer.sign(&unsigned).await {
            Ok(signed) => signed,
            Err(error) => {
                return SignOutcome::Transport(SignError::BackendUnavailable(error.to_string()))
            }
        };

        let Some((host, query)) = signed.split_once('?') else {
            return SignOutcome::Transport(SignError::BackendUnavailable(
                "the signer returned a socket URL with no query".into(),
            ));
        };
        let signed_parameter = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .any(|(key, value)| matches!(key, "X-Gnarly" | "X-Bogus") && !value.is_empty());
        if !signed_parameter {
            return SignOutcome::Transport(SignError::BackendUnavailable(
                "the signer returned no nonempty X-Gnarly or X-Bogus WebSocket signature".into(),
            ));
        }

        let result = FetchResult {
            cursor: COLD_START_CURSOR.into(),
            internal_ext: String::new(),
            route_params: route_params(query),
            heartbeat_duration: HEARTBEAT_DURATION_MS,
            need_ack: true,
            push_server: host.to_string(),
        };

        SignOutcome::Ok(SignedFetch {
            protobuf: result.encode(),
            cookies: self.session.clone(),
            user_agent: self.preset.user_agent(),
            signed_url: signed,
        })
    }
}

/// Split a signed query into the `route_params` map a client rebuilds its URL from.
///
/// Values are percent-decoded, because the client percent-encodes them again on the way out and
/// would otherwise send `%253D` where the signature covered `=`.
fn route_params(query: &str) -> Vec<(String, String)> {
    let mut params: Vec<(String, String)> = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = ttl_sign_core::params::percent_decode(value);
        // The query carries `version_code` twice and a map cannot; last wins, which is the same
        // collapse the client would perform. Measured to still be accepted.
        match params.iter_mut().find(|(name, _)| name == key) {
            Some(slot) => slot.1 = value,
            None => params.push((key.to_string(), value)),
        }
    }
    params
}

/// Classify the response.
///
/// Deliberately identical to the WebView's classification: a 200 with an empty body or an empty
/// `push_server` is a **rejection**, not a transient error, and a caller must not retry it as one.
pub fn build_outcome(
    status: u16,
    signed_url: &str,
    protobuf: Vec<u8>,
    cookies: CookieJar,
    preset: &Preset,
) -> SignOutcome {
    if status != 200 {
        return SignOutcome::Rejected(RejectReason::HttpStatus(status));
    }
    if protobuf.is_empty() {
        return SignOutcome::Rejected(RejectReason::EmptyBody);
    }
    match FetchResult::decode(&protobuf) {
        Ok(result) => {
            if let Some(reason) = result.rejection_reason() {
                return SignOutcome::Rejected(reason);
            }
        }
        Err(error) => return SignOutcome::Transport(SignError::Decode(error.to_string())),
    }
    SignOutcome::Ok(SignedFetch {
        protobuf,
        cookies,
        user_agent: preset.user_agent(),
        signed_url: signed_url.to_string(),
    })
}

impl SignerBackend for HeadlessBackend {
    fn transport(&self, request: TransportRequest) -> BackendFuture<'_> {
        Box::pin(async move { self.direct_socket(&request.room_id).await })
    }

    fn identity(&self) -> ClientIdentity {
        ClientIdentity::new(self.preset.user_agent())
    }
}

/// Default signing product, from the served-player fixture: the player signs
/// with `frontierSign` (`X-Bogus`). Callers needing the compatibility
/// `registerWsSigner`/`X-Gnarly` profile pass it explicitly to the signer.
/// Both profiles were verified against the same active room on 2026-10-25.
pub const TRANSPORT_PRODUCT: SigningProduct = SigningProduct::FrontierSign;

/// The socket path every signed result points at.
pub const TRANSPORT_PATH: &str = WS_REUSE_PATH;

#[cfg(test)]
mod tests {
    #[cfg(feature = "legacy-im-fetch")]
    #[tokio::test]
    async fn initial_chunked_fetch_is_bounded() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(socket.read(&mut request).unwrap() > 0);
            socket.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n8\r\n12345678\r\n8\r\nabcdefgh\r\n0\r\n\r\n").unwrap();
        });
        let response = reqwest::get(format!("http://{address}/")).await.unwrap();
        assert!(
            matches!(read_fetch_body(response, 12).await, Err(SignError::Transport(message)) if message.contains("exceeds 12"))
        );
        server.join().unwrap();
    }

    use super::*;
    use ttl_live_discovery::SignFuture;

    fn preset() -> Preset {
        Preset::new(
            ttl_sign_core::DevicePreset::chrome_linux(),
            ttl_sign_core::LocationPreset::us_east(),
            ttl_sign_core::ScreenPreset::FHD,
        )
    }

    struct FailingSigner;

    struct SuffixSigner(&'static str);
    impl UrlSigner for SuffixSigner {
        fn sign<'a>(&'a self, url: &'a str) -> SignFuture<'a> {
            Box::pin(async move { Ok(format!("{url}{}", self.0)) })
        }
    }

    #[tokio::test]
    async fn direct_transport_accepts_both_verified_signature_profiles_and_rejects_impostors() {
        for (suffix, accepted) in [
            ("&X-Gnarly=fixture", true),
            ("&X-Bogus=fixture", true),
            ("&X-Bogus=", false),
            ("&other=X-Gnarly=fixture", false),
            ("&not-X-Gnarly=fixture", false),
        ] {
            let backend = HeadlessBackend::new(
                HeadlessConfig::new(preset(), CookieJar::parse("sessionid=fixture")),
                Box::new(SuffixSigner(suffix)),
            )
            .unwrap();
            let outcome = backend
                .transport(TransportRequest::new("7300000000000000001"))
                .await;
            assert_eq!(matches!(outcome, SignOutcome::Ok(_)), accepted, "{suffix}");
        }
    }

    impl UrlSigner for FailingSigner {
        fn sign<'a>(&'a self, _url: &'a str) -> SignFuture<'a> {
            Box::pin(async move {
                Err(ttl_live_discovery::DiscoveryError::Signer(
                    "no signer".into(),
                ))
            })
        }
    }

    fn backend(session: CookieJar) -> HeadlessBackend {
        HeadlessBackend::new(
            HeadlessConfig::new(preset(), session),
            Box::new(FailingSigner),
        )
        .unwrap()
    }

    /// The guest case has to be visible up front: the endpoint accepts a guest and answers with
    /// nothing, which reads exactly like a closed room.
    #[test]
    fn an_unauthenticated_session_is_reported() {
        assert!(!backend(CookieJar::new()).is_authenticated());
        assert!(!backend(CookieJar::parse("ttwid=abc")).is_authenticated());
        assert!(backend(CookieJar::parse("sessionid=abc; ttwid=d")).is_authenticated());
        assert!(!backend(CookieJar::parse("sessionid=")).is_authenticated());
    }

    /// A signer that cannot run is a backend problem, never a rejection: a caller must not read it
    /// as "TikTok refused this room".
    #[tokio::test]
    async fn a_signer_failure_is_a_backend_error_not_a_rejection() {
        let outcome = backend(CookieJar::parse("sessionid=x"))
            .transport(TransportRequest::new("7300000000000000001"))
            .await;
        assert!(matches!(
            outcome,
            SignOutcome::Transport(SignError::BackendUnavailable(_))
        ));
    }

    #[test]
    fn a_non_200_is_a_rejection_with_its_status() {
        let outcome = build_outcome(
            429,
            "https://x.invalid/",
            vec![1],
            CookieJar::new(),
            &preset(),
        );
        assert!(matches!(
            outcome,
            SignOutcome::Rejected(RejectReason::HttpStatus(429))
        ));
    }

    /// The classification that matters most: an accepted-but-empty answer is a rejection, and is
    /// what both this backend and the WebView return for the same rooms.
    #[test]
    fn an_empty_body_is_a_rejection_not_a_success() {
        let outcome = build_outcome(
            200,
            "https://x.invalid/",
            Vec::new(),
            CookieJar::new(),
            &preset(),
        );
        assert!(matches!(
            outcome,
            SignOutcome::Rejected(RejectReason::EmptyBody)
        ));
    }

    #[test]
    fn an_undecodable_body_is_a_decode_error() {
        // A truncated varint cannot be a valid message.
        let outcome = build_outcome(
            200,
            "https://x.invalid/",
            vec![0xff],
            CookieJar::new(),
            &preset(),
        );
        assert!(matches!(
            outcome,
            SignOutcome::Transport(SignError::Decode(_))
        ));
    }

    #[test]
    fn the_identity_matches_the_preset_user_agent() {
        let backend = backend(CookieJar::new());
        assert_eq!(backend.identity().user_agent, preset().user_agent());
    }

    /// The default follows the served player (`frontierSign`); the verified
    /// `registerWsSigner` profile stays available as an explicit override.
    #[test]
    fn the_transport_route_uses_the_socket_signing_product() {
        assert_eq!(TRANSPORT_PRODUCT, SigningProduct::FrontierSign);
    }

    /// Every socket this backend signs carries the same `device_id`: minted
    /// once (here, with no `tt_webid` in the jar) and reused, never re-minted
    /// per reconnect.
    #[tokio::test]
    async fn device_id_is_stable_across_signed_sockets() {
        use std::sync::Mutex as StdMutex;
        struct RecordingSigner(std::sync::Arc<StdMutex<Vec<String>>>);
        impl UrlSigner for RecordingSigner {
            fn sign<'a>(&'a self, url: &'a str) -> SignFuture<'a> {
                Box::pin(async move {
                    self.0.lock().unwrap().push(url.to_string());
                    Ok(format!("{url}&X-Bogus=fixture"))
                })
            }
        }
        let seen = std::sync::Arc::new(StdMutex::new(Vec::new()));
        let backend = HeadlessBackend::new(
            HeadlessConfig::new(preset(), CookieJar::parse("sessionid=fixture")),
            Box::new(RecordingSigner(seen.clone())),
        )
        .unwrap();
        for _ in 0..2 {
            assert!(matches!(
                backend
                    .transport(TransportRequest::new("7300000000000000001"))
                    .await,
                SignOutcome::Ok(_)
            ));
        }
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        let device_id = |url: &str| {
            url.split("device_id=")
                .nth(1)
                .expect("device_id in signed url")
                .split('&')
                .next()
                .unwrap()
                .to_string()
        };
        assert_eq!(device_id(&seen[0]), device_id(&seen[1]));
        assert_eq!(device_id(&seen[0]).len(), 19);
    }

    /// A client rebuilds its URL from `route_params`, so what goes in there has to survive that.
    #[test]
    fn route_params_decode_values_and_collapse_the_duplicate_version_code() {
        let params = route_params(
            "version_code=180800&room_id=7&tz_name=America%2FNew_York&version_code=270000\
&X-Gnarly=ab%2Fcd",
        );
        let by_name = |name: &str| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            params.iter().filter(|(k, _)| k == "version_code").count(),
            1
        );
        // Last wins, which is the same collapse the client performs on its own map.
        assert_eq!(by_name("version_code").as_deref(), Some("270000"));
        // Decoded, because the client encodes them again on the way out.
        assert_eq!(by_name("tz_name").as_deref(), Some("America/New_York"));
        assert_eq!(by_name("X-Gnarly").as_deref(), Some("ab/cd"));
    }
}
