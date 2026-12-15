//! One startup check for the operator's configured account. No listener route,
//! guest fallback, redirects, retries or retained account response.
use reqwest::header::{HeaderValue, CONTENT_TYPE, COOKIE};
use serde_json::Value;
use std::time::Duration;
use ttl_sign_core::CookieJar;

const ACCOUNT: &str = "https://www.tiktok.com/passport/account/info/v2/";
const MAX_BYTES: usize = 256 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum AccountError {
    #[error("SessionExpired (1066): export a fresh account session")]
    SessionExpired,
    #[error("account export requires valid cookies and a passport CSRF token")]
    InvalidExport,
    #[error("account check failed during transport")]
    Transport,
    #[error("account check refused (HTTP {0})")]
    Http(u16),
    #[error("account check refused by the provider")]
    Refused,
    #[error("invalid or oversized account response")]
    InvalidResponse,
}

fn sensitive(value: &str) -> Result<HeaderValue, AccountError> {
    let mut header = HeaderValue::from_str(value).map_err(|_| AccountError::InvalidExport)?;
    header.set_sensitive(true);
    Ok(header)
}

pub(crate) async fn validate(jar: &CookieJar, timeout: Duration) -> Result<(), AccountError> {
    if !jar.is_authenticated() {
        return Ok(());
    }
    let csrf = jar
        .get("passport_csrf_token")
        .or_else(|| jar.get("passport_csrf_token_default"))
        .filter(|value| !value.trim().is_empty())
        .ok_or(AccountError::InvalidExport)?;
    let cookie = sensitive(&jar.to_cookie_string())?;
    let csrf = sensitive(csrf)?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout.min(Duration::from_secs(15)))
        .build()
        .map_err(|_| AccountError::Transport)?;
    let response = client
        .post(ACCOUNT)
        .header(COOKIE, cookie)
        .header("x-tt-passport-csrf-token", csrf)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("aid=8311&language=en&need_group_app_id=1")
        .send()
        .await
        .map_err(|_| AccountError::Transport)?;
    check_response(response).await
}

async fn check_response(mut response: reqwest::Response) -> Result<(), AccountError> {
    if !response.status().is_success() {
        return Err(AccountError::Http(response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(bytes) = response
        .chunk()
        .await
        .map_err(|_| AccountError::Transport)?
    {
        if bytes.len() > MAX_BYTES - body.len() {
            return Err(AccountError::InvalidResponse);
        }
        body.extend_from_slice(&bytes);
    }
    interpret(&body)
}

fn interpret(body: &[u8]) -> Result<(), AccountError> {
    let response: Value =
        serde_json::from_slice(body).map_err(|_| AccountError::InvalidResponse)?;
    let data = &response["data"];
    let code = data
        .get("error_code")
        .or_else(|| response.get("error_code"));
    if let Some(code) = code {
        match code.as_i64().or_else(|| code.as_str()?.parse().ok()) {
            Some(1066) => return Err(AccountError::SessionExpired),
            Some(0) => {}
            Some(_) => return Err(AccountError::Refused),
            None => return Err(AccountError::InvalidResponse),
        }
    }
    match response["message"].as_str() {
        Some("success") if data.as_object().is_some_and(|account| !account.is_empty()) => Ok(()),
        Some("error") => Err(AccountError::Refused),
        _ => Err(AccountError::InvalidResponse),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn guest_skips_passport_and_incomplete_accounts_fail_before_io() {
        assert_eq!(
            validate(&CookieJar::parse("ttwid=guest"), Duration::ZERO).await,
            Ok(())
        );
        for marker in ["sessionid", "sessionid_ss"] {
            let jar = CookieJar::parse(&format!("ttwid=test; {marker}=test"));
            assert_eq!(
                validate(&jar, Duration::ZERO).await,
                Err(AccountError::InvalidExport)
            );
        }
        assert!(!format!("{:?}", sensitive("private-value").unwrap()).contains("private-value"));
    }

    #[tokio::test]
    async fn http_refusals_and_oversized_bodies_are_terminal() {
        for status in [301, 401, 403, 429, 503] {
            let response = http::Response::builder()
                .status(status)
                .body(r#"{"message":"error","data":{"error_code":1066}}"#)
                .unwrap();
            assert_eq!(
                check_response(response.into()).await,
                Err(AccountError::Http(status))
            );
        }
        let oversized = http::Response::new(vec![b' '; MAX_BYTES + 1]);
        assert_eq!(
            check_response(oversized.into()).await,
            Err(AccountError::InvalidResponse)
        );
        let success = http::Response::new(r#"{"message":"success","data":{"user_id":"42"}}"#);
        assert_eq!(check_response(success.into()).await, Ok(()));
    }

    #[test]
    fn only_explicit_expiry_is_session_expired() {
        assert_eq!(
            interpret(br#"{"message":"success","data":{"user_id":"42"}}"#),
            Ok(())
        );
        for body in [
            r#"{"message":"error","data":{"error_code":1066}}"#,
            r#"{"error_code":"1066"}"#,
        ] {
            assert_eq!(
                interpret(body.as_bytes()),
                Err(AccountError::SessionExpired)
            );
        }
        assert_eq!(
            interpret(br#"{"message":"error","data":{"error_code":1093}}"#),
            Err(AccountError::Refused)
        );
        for body in ["", "html", "{}", r#"{"message":"success","data":{}}"#] {
            assert_eq!(
                interpret(body.as_bytes()),
                Err(AccountError::InvalidResponse)
            );
        }
    }
}
