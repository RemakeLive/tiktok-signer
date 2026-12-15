//! Reduced field shapes from the retained October batches. Values are synthetic.
//! Handwritten wire bytes keep the checks independent of the generated types.
use serde_json::{json, Value};
use ttl_live_events::{
    decode_event_envelope, method::*, AuditReport, EventBatch, JsonMode, LiveEvent,
    NormalizationStatus as Status, MAX_EXTRA_ENTRIES, MAX_FEATURE_PROPERTIES, MAX_STUDIO_ITEMS,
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

/// Duplicate `extra` keys on the wire collapse in the decoded HashMap
/// (last value wins): `extra_count` is the unique-key count of the
/// retained map, not the raw wire entry count. Bytes are hand-built
/// (field 10, repeated map entry `key=1` / `value=2`) because a Prost
/// HashMap cannot encode duplicate keys.
#[test]
fn game_revenue_tips_duplicate_extra_keys_collapse_last_wins() {
    let first = bytes(Writer::new().str_field(1, "k").str_field(2, "first"));
    let second = bytes(Writer::new().str_field(1, "k").str_field(2, "second"));
    let payload = bytes(
        Writer::new()
            .bytes_field(10, &first)
            .bytes_field(10, &second),
    );
    let decoded = decode_event_envelope(GAME_REVENUE_TIPS, 9, false, &payload);
    assert_eq!(decoded.normalization_status, Status::Normalized);
    let LiveEvent::GameRevenueTips(event) = decoded.normalized().unwrap() else {
        panic!("expected game revenue tips");
    };
    assert_eq!(event.extra_count, 1);
    assert_eq!(event.extra.len(), 1);
    assert_eq!(event.extra.get("k").map(String::as_str), Some("second"));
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

fn text_of(s: &str) -> Vec<u8> {
    bytes(Writer::new().str_field(2, s))
}

#[test]
fn second_pass_vendored_messages_normalize() {
    // BindingGift nests a full gift message; assert structurally instead
    // of comparing the whole nested GiftEvent JSON.
    let binding = decode_event_envelope(
        BINDING_GIFT,
        9,
        false,
        &nested(1, Writer::new().u64_field(2, 99)),
    );
    assert_eq!(binding.normalization_status, Status::Normalized);
    assert!(binding.schema.is_known());
    let LiveEvent::BindingGift(e) = binding.normalized().unwrap() else {
        panic!("expected binding gift");
    };
    assert_eq!(e.gift.as_ref().map(|g| g.gift_id), Some(99));

    check(
        SUBSCRIPTION_NOTIFY,
        bytes(Writer::new().u64_field(3, 1)),
        json!({"type":"subscription_notify","exhibition_type":"1"}),
    );
    check(
        ANCHOR_GET_SUB_QUOTA,
        bytes(Writer::new().str_field(2, "quota")),
        json!({"type":"anchor_get_sub_quota","description":"quota"}),
    );
    check(
        SUBSCRIPTION_GUIDE,
        bytes(
            Writer::new()
                .bytes_field(2, &text_of("desc"))
                .bytes_field(3, &text_of("join"))
                .str_field(4, "https://example.test/btn")
                .str_field(5, "scene-x")
                .u64_field(6, 7),
        ),
        json!({"type":"sub_capsule","description":"desc","btn_name":"join","btn_url":"https://example.test/btn","capsule_scene":"scene-x","from_user_id":"7"}),
    );
    check(
        GAME_REQ_SET_GUESS,
        bytes(
            Writer::new()
                .bytes_field(2, &text_of("toast"))
                .str_field(3, "10")
                .str_field(4, "limit")
                .str_field(5, "caps"),
        ),
        json!({"type":"game_req_set_guess","toast_context":"toast","request_cnt_str":"10","limit_supremacy_str":"limit","capsule_cnt_str":"caps"}),
    );
    let action = bytes(
        Writer::new()
            .u64_field(1, 1)
            .u64_field(2, 15)
            .u64_field(3, 5)
            .str_field(5, "act"),
    );
    let button = bytes(
        Writer::new()
            .u64_field(1, 14)
            .bytes_field(2, &text_of("go"))
            .str_field(3, "sch"),
    );
    // Descriptor field 10 (`extra`) is a map: each entry is a nested
    // message with key at 1 and value at 2, repeated per entry.
    let extra_alpha = bytes(Writer::new().str_field(1, "alpha").str_field(2, "one"));
    let extra_beta = bytes(Writer::new().str_field(1, "beta").str_field(2, "two"));
    check(
        GAME_REVENUE_TIPS,
        bytes(
            Writer::new()
                .u64_field(1, 7)
                .bytes_field(2, &text_of("tips"))
                .str_field(3, "a")
                .str_field(3, "b")
                .bytes_field(4, &action)
                .u64_field(5, 99)
                .u64_field(6, 30)
                .u64_field(7, 60)
                .bytes_field(8, &text_of("btn"))
                .bytes_field(9, &text_of("ttl"))
                .bytes_field(10, &extra_alpha)
                .bytes_field(10, &extra_beta)
                .str_field(11, "cat")
                .bytes_field(12, &button)
                .bytes_field(100, &[]),
        ),
        json!({"type":"game_revenue_tips","rule_id":"7","tips_text":"tips","fillin_count":"2","fillin_texts":["a","b"],"action":{"action_type":"1","jump_page":"15","follow_user_id":"5","action_schema":"act"},"priority":"99","show_duration_inapp":"30","show_duration_outapp":"60","button_text":"btn","title_text":"ttl","extra_count":"2","extra":{"alpha":"one","beta":"two"},"category_id":"cat","button_count":"1","buttons":[{"jump_page":"14","button_text":"go","action_schema":"sch"}]}),
    );
    let option = bytes(
        Writer::new()
            .bytes_field(1, &bytes(Writer::new().str_field(2, "A")))
            .bytes_field(2, &bytes(Writer::new().u64_field(1, 3).u64_field(2, 4)))
            .u64_field(3, 1)
            .str_field(4, "o1"),
    );
    let template = bytes(
        Writer::new()
            .u64_field(1, 42)
            .bytes_field(2, &bytes(Writer::new().bytes_field(4, &text_of("T"))))
            .bytes_field(3, &option)
            .str_field(4, "g")
            .u64_field(5, 2)
            .u64_field(6, 3),
    );
    check(
        GUESS_QUESTION_AUDIT,
        bytes(Writer::new().bytes_field(2, &template)),
        json!({"type":"guess_question_audit","template_id_str":"42","title":"T","game_type_name":"g","audit_status":"2","audit_detail":"3","option_count":"1","options":[{"text":"A","serial_num":"1","option_id_str":"o1","member_num":"3","points_num":"4"}]}),
    );
    check(
        AUDIENCE_RESERVE_USER_STATE,
        bytes(
            Writer::new()
                .u64_field(2, 7)
                .u64_field(3, 1)
                .bytes_field(4, &bytes(Writer::new().u64_field(1, 11).u64_field(2, 22)))
                .bytes_field(100, &bytes(Writer::new().u64_field(1, 33)))
                .bytes_field(101, &bytes(Writer::new().u64_field(1, 44)))
                .bytes_field(102, &bytes(Writer::new().u64_field(1, 55)))
                .bytes_field(103, &bytes(Writer::new().u64_field(1, 66))),
        ),
        json!({"type":"audience_reserve_user_state","room_id":"7","reserve_type":"1","user_id":"11","reserve_id":"22","reserve_from_user_id":"33","cancel_from_user_id":"44","reply_from_user_id":"55","reject_from_user_id":"66"}),
    );
    let show_user = bytes(Writer::new().u64_field(1, 11).str_field(5, "nick"));
    let show_content = bytes(
        Writer::new()
            .u64_field(1, 7)
            .u64_field(3, 9)
            .bytes_field(7, &bytes(Writer::new().u64_field(1, 60)))
            .bytes_field(9, &show_user),
    );
    check(
        LIVE_SHOW,
        bytes(
            Writer::new()
                .u64_field(2, 3)
                .bytes_field(3, &show_content)
                .u64_field(4, 5)
                .bytes_field(
                    5,
                    &bytes(
                        Writer::new()
                            .u64_field(1, 21)
                            .u64_field(2, 1)
                            .str_field(3, "op")
                            .str_field(4, "disp"),
                    ),
                ),
        ),
        json!({"type":"live_show","message_type":"3","show_user_finish_reason":"5","operator":{"user_id":"21","operator_type":"1","nick_name":"op","display_id":"disp"},"show":{"room_id":"7","channel_id":"0","show_id":"9","show_status":"0","version":"0","show_create_time":"0","duration_per_guest":"60","showing_count":"1","showing_users":[{"user_id":"11","status":"0","order":"0","nickname":"nick","score":"0","linkmic_id_str":""}],"finished_count":"0"}}),
    );
    let member = bytes(
        Writer::new()
            .str_field(1, "u1")
            .str_field(3, "Nick")
            .u64_field(5, 100),
    );
    check(
        PLAY_TOGETHER,
        bytes(
            Writer::new()
                .u64_field(2, 3)
                .bytes_field(
                    3,
                    &bytes(
                        Writer::new()
                            .str_field(1, "pt1")
                            .u64_field(4, 6)
                            .u64_field(8, 31)
                            .bytes_field(
                                12,
                                &bytes(Writer::new().str_field(1, "tpl").str_field(4, "TplTitle")),
                            ),
                    ),
                )
                .bytes_field(
                    4,
                    &bytes(Writer::new().bytes_field(1, &member).u64_field(4, 9)),
                )
                .bytes_field(
                    5,
                    &bytes(
                        Writer::new()
                            .u64_field(1, 1)
                            .u64_field(2, 8)
                            .u64_field(3, 9),
                    ),
                ),
        ),
        json!({"type":"play_together","message_type":"3","permit_notice":{"permit_type":"1","pick_time":"8","service_time":"9"},"basic_info":{"play_together_id":"pt1","description":"","apply_note":"","status":"6","apply_limit_type":"0","apply_user_num":"0","is_applying":false,"creator_id":"31","creator_nick_name":"","business_version":"0","is_open_bulletin_board":false,"template_id":"tpl","template_title":"TplTitle"},"list_change":{"apply_count":"1","apply_members":[{"user_id":"u1","nick_name":"Nick","apply_time":"100","is_send_gift":false,"application_id_str":""}],"history_count":"0","pick_count":"0","service_time":"9"}}),
    );
}

#[test]
fn sub_capsule_alias_dispatches_to_the_same_normaliser() {
    let payload = bytes(
        Writer::new()
            .bytes_field(2, &text_of("desc"))
            .u64_field(6, 7),
    );
    let envelope = decode_event_envelope(SUB_CAPSULE, 9, false, &payload);
    assert_eq!(envelope.normalization_status, Status::Normalized);
    assert_eq!(envelope.method(), SUB_CAPSULE);
    assert!(envelope.schema.is_known());
    assert!(matches!(
        envelope.normalized(),
        Some(LiveEvent::SubCapsule(_))
    ));
    assert_eq!(envelope.event.method(), SUBSCRIPTION_GUIDE);
}

#[test]
fn game_revenue_tips_extra_map_entries_survive_and_cap() {
    let entry = |key: &str, value: &str| bytes(Writer::new().str_field(1, key).str_field(2, value));
    // (a) Both map entries are preserved, keyed exactly as sent.
    let payload = bytes(
        Writer::new()
            .bytes_field(10, &entry("first", "1"))
            .bytes_field(10, &entry("second", "2")),
    );
    let envelope = decode_event_envelope(GAME_REVENUE_TIPS, 9, false, &payload);
    assert_eq!(envelope.normalization_status, Status::Normalized);
    let LiveEvent::GameRevenueTips(tips) = envelope.normalized().unwrap() else {
        panic!("expected game revenue tips");
    };
    assert_eq!(tips.extra_count, 2);
    assert_eq!(tips.extra.len(), 2);
    assert_eq!(tips.extra.get("first").map(String::as_str), Some("1"));
    assert_eq!(tips.extra.get("second").map(String::as_str), Some("2"));

    // (b) A 128-byte value needs a multi-byte length varint inside the
    // map entry; it must still decode in full.
    let long_value = "x".repeat(128);
    let payload = bytes(Writer::new().bytes_field(10, &entry("long", &long_value)));
    let envelope = decode_event_envelope(GAME_REVENUE_TIPS, 9, false, &payload);
    assert_eq!(envelope.normalization_status, Status::Normalized);
    let LiveEvent::GameRevenueTips(tips) = envelope.normalized().unwrap() else {
        panic!("expected game revenue tips");
    };
    assert_eq!(tips.extra_count, 1);
    assert_eq!(tips.extra.get("long").map(String::len), Some(128));
    assert_eq!(
        tips.extra.get("long").map(String::as_str),
        Some(long_value.as_str())
    );

    // The cap keeps the first MAX_EXTRA_ENTRIES keys in sorted order
    // while extra_count keeps reporting the wire total.
    let mut writer = Writer::new();
    for index in 0..(MAX_EXTRA_ENTRIES + 8) {
        let key = format!("k{index:02}");
        let value = format!("v{index:02}");
        let entry = entry(&key, &value);
        writer.bytes_field(10, &entry);
    }
    let payload = bytes(&mut writer);
    let envelope = decode_event_envelope(GAME_REVENUE_TIPS, 9, false, &payload);
    assert_eq!(envelope.normalization_status, Status::Normalized);
    let LiveEvent::GameRevenueTips(tips) = envelope.normalized().unwrap() else {
        panic!("expected game revenue tips");
    };
    assert_eq!(tips.extra_count, MAX_EXTRA_ENTRIES + 8);
    assert_eq!(tips.extra.len(), MAX_EXTRA_ENTRIES);
    assert!(tips.extra.contains_key("k00"));
    assert!(!tips.extra.contains_key(&format!("k{MAX_EXTRA_ENTRIES:02}")));
}

#[test]
fn room_pin_content_msg_id_follows_studio_source_order() {
    // Studio `_getSourceMsgId` (chunk 94598) consults only chat (2),
    // social (3), then gift (4) `common.msgId`. Member (5) and like
    // (6) pins yield no content id, exactly as Studio sends "".
    let nested = |msg_id: u64| {
        bytes(Writer::new().bytes_field(1, &bytes(Writer::new().u64_field(2, msg_id))))
    };
    let with_blocks = |blocks: &[(u32, u64)]| {
        let mut writer = Writer::new();
        for (field, msg_id) in blocks {
            let block = nested(*msg_id);
            writer.bytes_field(*field, &block);
        }
        bytes(&mut writer)
    };
    for (field, msg_id) in [(2_u32, 777_u64), (3, 55), (4, 66)] {
        let envelope = decode_event_envelope(ROOM_PIN, 9, false, &with_blocks(&[(field, msg_id)]));
        assert_eq!(envelope.normalization_status, Status::Normalized);
        let LiveEvent::RoomPin(pin) = envelope.normalized().unwrap() else {
            panic!("expected room pin");
        };
        assert_eq!(pin.content_msg_id, Some(msg_id as i64), "field {field}");
        let data: Value =
            serde_json::from_str(&envelope.to_json(JsonMode::Normalized).unwrap()).unwrap();
        assert_eq!(data["content_msg_id"], json!(msg_id.to_string()));
    }
    for field in [5_u32, 6] {
        let envelope = decode_event_envelope(ROOM_PIN, 9, false, &with_blocks(&[(field, 55)]));
        assert_eq!(envelope.normalization_status, Status::Normalized);
        let LiveEvent::RoomPin(pin) = envelope.normalized().unwrap() else {
            panic!("expected room pin");
        };
        assert_eq!(
            pin.content_msg_id, None,
            "field {field} must not supply an id"
        );
        let data: Value =
            serde_json::from_str(&envelope.to_json(JsonMode::Normalized).unwrap()).unwrap();
        assert!(data.get("content_msg_id").is_none(), "field {field}");
    }
    // Chat wins over gift, and social wins over gift, when several
    // blocks ride in the same pin.
    for (blocks, expected) in [
        (&[(2_u32, 111_u64), (4, 333)][..], Some(111_i64)),
        (&[(3_u32, 222_u64), (4, 333)][..], Some(222_i64)),
    ] {
        let envelope = decode_event_envelope(ROOM_PIN, 9, false, &with_blocks(blocks));
        let LiveEvent::RoomPin(pin) = envelope.normalized().unwrap() else {
            panic!("expected room pin");
        };
        assert_eq!(pin.content_msg_id, expected);
    }
    let bare = decode_event_envelope(ROOM_PIN, 9, false, &[]);
    let LiveEvent::RoomPin(pin) = bare.normalized().unwrap() else {
        panic!("expected room pin");
    };
    assert_eq!(pin.content_msg_id, None);
    let data: Value = serde_json::from_str(&bare.to_json(JsonMode::Normalized).unwrap()).unwrap();
    assert!(data.get("content_msg_id").is_none());
}
