//! Manual, unsigned public discovery check. No cookies, credentials or participant data in output.
use serde_json::{json, Value};
use std::time::{Duration, SystemTime};
use ttl_live_discovery::{DiscoveryClient, DiscoveryError};
use ttl_sign_core::{DevicePreset, LocationPreset, Preset, ScreenPreset};

fn outcome(error: &DiscoveryError) -> Value {
    match error {
        DiscoveryError::Status { status } => json!({"result":"http_error","status":status}),
        DiscoveryError::Transport(_) => json!("transport_error"),
        DiscoveryError::Decode(_) => json!("decode_error"),
        DiscoveryError::UserNotFound(_) => json!("not_found"),
        DiscoveryError::NoRoom(_) => json!("offline"),
        DiscoveryError::Refused(_) => json!("refused"),
        DiscoveryError::EmptyResponse => json!("empty_response"),
        DiscoveryError::TooLarge(_) => json!("size_limit"),
        DiscoveryError::Signer(_) => json!("unexpected_signing"),
    }
}

async fn check(handle: &str, report: &mut Value) -> Result<(), DiscoveryError> {
    let preset = Preset::new(
        DevicePreset::chrome_linux(),
        LocationPreset::us_east(),
        ScreenPreset::FHD,
    );
    report["route"] = json!("lookup");
    let client = DiscoveryClient::with_timeout(&preset, Duration::from_secs(15))?;
    let room = client.room_lookup(handle).await?;
    report["lookup"] = json!("ok");
    if !room.is_live() {
        report["result"] = json!("offline");
        return Ok(());
    }
    report["route"] = json!("room_info");
    client.room_info(&room.room_id).await?;
    report["room_info"] = json!("ok");
    report["route"] = json!("gift_list");
    client.gift_list(&room.room_id).await?;
    report["gift_list"] = json!("ok");
    report["result"] = json!("ok");
    Ok(())
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let usage = "usage: discovery-canary --live HANDLE";
    if args.len() != 2 || args[0] != "--live" {
        eprintln!("{usage}");
        return std::process::ExitCode::from(2);
    }
    let handle = args[1].strip_prefix('@').unwrap_or(&args[1]);
    if handle.is_empty()
        || handle.len() > 64
        || !handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.".contains(&c))
    {
        eprintln!("{usage}");
        return std::process::ExitCode::from(2);
    }
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut report = json!({"observed_at_unix":now,"signed":false});
    let result = check(handle, &mut report).await;
    if let Err(error) = &result {
        report["result"] = outcome(error);
    }
    println!("{report}");
    std::process::ExitCode::from(u8::from(result.is_err()))
}

#[test]
fn reports_only_sanitized_categories() {
    assert_eq!(
        outcome(&DiscoveryError::Refused("sensitive".into())),
        json!("refused")
    );
    assert_eq!(
        outcome(&DiscoveryError::Status { status: 403 })["status"],
        403
    );
}
