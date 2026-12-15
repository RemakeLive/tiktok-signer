//! Reduced field shapes from the retained October batches. Values are synthetic.
//! Handwritten wire bytes keep the checks independent of the generated types.
use serde_json::{json, Value};
use ttl_live_events::{
    decode_event_envelope, method::*, AuditReport, EventBatch, JsonMode, LiveEvent,
    NormalizationStatus as Status, MAX_FEATURE_PROPERTIES, MAX_STUDIO_ITEMS,
};
use ttl_sign_core::proto::Writer;

fn bytes(w: &mut Writer) -> Vec<u8> {
    w.clone().finish()
}

fn nested(tag: u32, field: &mut Writer) -> Vec<u8> {
    bytes(Writer::new().bytes_field(tag, &bytes(field)))
}

fn check(method: &str, payload: Vec<u8>, expected: Value) {
    let e = decode_event_envelope(method, 9, false, &payload);
    assert_eq!(e.normalization_status, Status::Normalized, "{method}");
    assert_eq!(e.event.method(), method);
    assert!(e.schema.is_known());
    assert_eq!(e.raw_payload(), payload);
    let normalized = e.normalized().unwrap();
    let data: Value = serde_json::from_str(&e.to_json(JsonMode::Normalized).unwrap()).unwrap();
    for (key, value) in expected.as_object().unwrap() {
        assert_eq!(&data[key], value, "{method}.{key}");
    }
    let roundtrip: LiveEvent =
        serde_json::from_value(serde_json::to_value(normalized).unwrap()).unwrap();
    assert_eq!(&roundtrip, normalized);
    let malformed = decode_event_envelope(method, 9, false, &[0x12, 5, 1]);
    assert_eq!(malformed.normalization_status, Status::MalformedWire);
    assert_eq!(malformed.raw_payload(), &[0x12, 5, 1]);
}

#[test]
fn retained_room_shapes_have_typed_fields() {
    check(
        COMMENT_TRAY,
        bytes(
            Writer::new()
                .str_field(2, "hello")
                .u64_field(3, 2)
                .u64_field(4, 3)
                .u64_field(5, 4)
                .u64_field(6, 9007199254740993),
        ),
        json!({"type":"comment_tray","content":"hello","content_type":"2","count":"3","chat_time":"4","tray_id":"9007199254740993"}),
    );
    let map = bytes(Writer::new().str_field(1, "option").str_field(2, "yes"));
    check(
        GAME_SERVER_FEATURE,
        nested(
            2,
            Writer::new()
                .u64_field(1, 7)
                .str_field(2, "on")
                .bytes_field(3, &map),
        ),
        json!({"features":[{"id":"7","value":"on","property_count":"1","value_map":{"option":"yes"}}]}),
    );
    check(
        UPDATE_SHARE_REVENUE_NOTICE,
        bytes(
            Writer::new()
                .u64_field(2, 17)
                .bytes_field(3, &[8, 8, 16, 4])
                .bytes_field(4, &[8, 5, 16, 9, 24, 3]),
        ),
        json!({"room_id":"17","legacy":{"version":"4","value":"8","ratio":null},"structured":{"version":"5","value":"9","ratio":"3"}}),
    );
    check(
        PRIVILEGE_ADVANCE,
        bytes(
            Writer::new()
                .bytes_field(2, &[24, 1])
                .str_field(3, "scene")
                .bytes_field(4, &[8, 7])
                .bytes_field(
                    5,
                    &bytes(
                        Writer::new()
                            .str_field(1, "javascript:ignored")
                            .str_field(1, "https://example.test/icon"),
                    ),
                )
                .str_field(8, "sub"),
        ),
        json!({"scene":"scene","priority":"7","left_icon_url":"https://example.test/icon","sub_type":"sub"}),
    );
    check(
        AI_SUMMARY,
        bytes(
            Writer::new()
                .str_field(2, "room")
                .bytes_field(5, &bytes(Writer::new().str_field(2, "title")))
                .bytes_field(
                    6,
                    &bytes(Writer::new().str_field(1, "es").str_field(2, "resumen")),
                )
                .u64_field(11, 1)
                .u64_field(12, 80),
        ),
        json!({"type":"ai_summary","title":"title","summaries":[{"language":"es","content":"resumen"}],"require_stay":true,"stay_duration_ms":"80"}),
    );
    // The retained host-board events carry only the position, without any board entries.
    check(
        HOST_BOARD,
        nested(2, Writer::new().bytes_field(3, &[16, 3])),
        json!({"alignment":"3","board_count":"0"}),
    );
    check(
        HOT_ROOM,
        nested(
            2,
            Writer::new()
                .str_field(1, "biz")
                .u64_field(2, 7)
                .u64_field(3, 1)
                .u64_field(4, 2)
                .u64_field(5, 1)
                .u64_field(6, u64::MAX)
                .bytes_field(7, &[8, 1, 16, 8]),
        ),
        json!({"business":"biz","room_id":"7","is_hot":true,"timestamp":u64::MAX.to_string(),"states":[{"reason":"1","enter_ts":"8"}]}),
    );
    check(
        STREAM_STATUS,
        nested(
            2,
            Writer::new()
                .u64_field(1, 7)
                .u64_field(3, 2)
                .u64_field(4, 43),
        ),
        json!({"streams":[{"stream_id":"7","pre_status":"0","cur_status":"2","change_timestamp":"43"}]}),
    );
}

#[test]
fn synthetic_extension_shapes() {
    check(
        GIFT_GALLERY,
        bytes(
            Writer::new()
                .bytes_field(2, &[8, 6, 16, 1])
                .u64_field(5, 3)
                .u64_field(21, 1),
        ),
        json!({"lighted_up_gift_id":"6","high_value":true,"msg_type":"3","all_sponsored":true}),
    );
    check(
        FANS_EVENT,
        bytes(
            Writer::new()
                .u64_field(11, 2)
                .bytes_field(12, &[24, 5, 32, 2, 80, 1])
                .bytes_field(13, &[24, 3]),
        ),
        json!({"level":"2","score":"5","is_super_fan":true,"upgraded_level":"3"}),
    );
    check(
        ANCHOR_TOOL_MODIFICATION,
        nested(
            2,
            Writer::new()
                .u64_field(3, 14)
                .str_field(4, "tool")
                .u64_field(27, 6),
        ),
        json!({"effect_id":"14","name":"tool","status":"6"}),
    );
    check(
        GAME_GUESS_PIN_CARD,
        nested(
            2,
            Writer::new()
                .str_field(6, "r")
                .u64_field(7, 5)
                .u64_field(8, 1),
        ),
        json!({"round_id":"r","pin_card_type":"5","is_auto_pin":true}),
    );
    check(
        GAME_GUESS_TOAST,
        bytes(
            Writer::new()
                .str_field(2, "r")
                .str_field(8, "x")
                .u64_field(9, 4),
        ),
        json!({"round_id":"r","option_id":"x","dismiss_seconds":"4"}),
    );
    let round = bytes(Writer::new().str_field(2, "r").u64_field(7, 3));
    check(
        GAME_GUESS_WIDGETS,
        nested(
            2,
            Writer::new().bytes_field(1, &bytes(Writer::new().bytes_field(2, &round))),
        ),
        json!({"widget_count":"1","widgets":[{"round_id":"r","status":"3","win_option":"","corrected_option":"","title":"","total_bet_members":"0","end_time":"0","version_id":"0"}]}),
    );
}

#[test]
fn bounded_feature_maps_are_deterministic_across_decodes() {
    let mut feature = Writer::new();
    for n in (0..MAX_FEATURE_PROPERTIES + 3).rev() {
        feature.bytes_field(
            3,
            &bytes(
                Writer::new()
                    .str_field(1, &format!("{n:03}"))
                    .str_field(2, "ok"),
            ),
        );
    }
    let mut payload = Writer::new();
    payload.bytes_field(2, &feature.finish());
    for _ in 0..MAX_STUDIO_ITEMS {
        payload.bytes_field(2, &[8, 1]);
    }
    let payload = payload.finish();
    let first = decode_event_envelope(GAME_SERVER_FEATURE, 1, false, &payload);
    assert_eq!(
        first.event,
        decode_event_envelope(GAME_SERVER_FEATURE, 2, false, &payload).event
    );
    let LiveEvent::GameServerFeature(e) = first.event else {
        panic!("missing features")
    };
    assert_eq!(e.feature_count, MAX_STUDIO_ITEMS + 1);
    assert_eq!(e.features.len(), MAX_STUDIO_ITEMS);
    assert_eq!(e.features[0].property_count, MAX_FEATURE_PROPERTIES + 3);
    assert_eq!(e.features[0].value_map.len(), MAX_FEATURE_PROPERTIES);
    assert!(e.features[0].value_map.contains_key("000"));
}

#[test]
fn report_reconciles_semantic_wire_unsupported_and_failed_even_with_untracked_names() {
    let mut report = AuditReport::default();
    report.observe(&EventBatch {
        events: vec![
            decode_event_envelope(COMMENT_TRAY, 1, false, &[32, 1]),
            decode_event_envelope(&"x".repeat(257), 2, false, &[8, 1]),
            decode_event_envelope("WebcastImEnterRoomMessage", 3, false, &[8, 1]),
            decode_event_envelope(HOST_BOARD, 4, false, &[0xff]),
        ],
        ..Default::default()
    });
    assert_eq!(report.events, 4);
    assert_eq!(report.untracked_methods, 1);
    assert_eq!(report.normalization.values().sum::<u64>(), report.events);
    for status in [
        Status::Normalized,
        Status::RawWire,
        Status::UnsupportedMethod,
        Status::MalformedWire,
    ] {
        assert_eq!(report.normalization[&status], 1);
    }
}

/// The aggregate establishes which dispatch paths must exist. Only the
/// retained batches can establish payload-level coverage for those paths.
#[test]
fn every_historical_method_still_has_a_typed_dispatch_path() {
    let audit: Value = serde_json::from_str(include_str!(
        "../../../fixtures/research/live-audit-2026-10-25.json"
    ))
    .unwrap();
    let counts = audit["method_counts"].as_object().unwrap();
    assert_eq!(counts.len(), 37);
    let mut total = 0;
    for (method, count) in counts {
        let event = decode_event_envelope(method, 0, false, &[]);
        assert_eq!(event.normalization_status, Status::Normalized, "{method}");
        assert!(event.normalized().is_some(), "{method}");
        total += count.as_u64().unwrap();
    }
    assert_eq!(total, 12_829);
}

/// October traffic. Rebuild only the observed field paths with synthetic
/// values. Do not retain user data, asset identifiers or internal links.
#[test]
fn reduced_gallery_and_fans_guidance_match_recorded_shapes() {
    let gift = bytes(
        Writer::new()
            .u64_field(1, 42)
            .bytes_field(3, &[])
            .str_field(4, "icon"),
    );
    let gallery = bytes(
        Writer::new()
            .bytes_field(2, &gift)
            .bytes_field(3, &[])
            .bytes_field(4, &[])
            .u64_field(5, 1)
            .bytes_field(51, &[])
            .str_field(52, "test")
            .bytes_field(53, &[]),
    );
    check(
        GIFT_GALLERY,
        gallery,
        json!({"type":"gift_gallery","msg_type":"1","lighted_up_gift_id":"42","all_sponsored":false}),
    );
    let mut container = Writer::new();
    container.str_field(1, "guide");
    for key in ["a", "b", "c"] {
        container.bytes_field(
            101,
            &bytes(Writer::new().str_field(1, key).str_field(2, "test")),
        );
    }
    let guidance = bytes(
        Writer::new()
            .bytes_field(1, &bytes(Writer::new().str_field(2, "example")))
            .bytes_field(
                2,
                &bytes(Writer::new().str_field(1, "https://example.test/icon")),
            )
            .u64_field(5, 2)
            .bytes_field(103, &container.finish()),
    );
    let fans = bytes(
        Writer::new()
            .u64_field(11, 7)
            .bytes_field(21, &bytes(Writer::new().bytes_field(6, &guidance))),
    );
    check(
        FANS_EVENT,
        fans,
        json!({"type":"fans","event_type":"7","entrance_guidance":{
            "guidance_type":"2","text":"example","icon_url":"https://example.test/icon",
            "container_text":null,"has_link":false,"extra_count":"3"
        }}),
    );
}
