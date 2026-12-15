//! Full spectator coverage: RawWire labelling, Digg alias, System, the
//! vendored Cohost/BattleGameplay/Competition descriptors, league maps on
//! LinkMicBattle, and the additive Gift/LiveEmote fields. All payloads are
//! synthetic encodings built with the generated types (the fixture pattern
//! used by `emotes.rs`/`gift_image.rs`); no captured traffic is required.

use std::collections::HashMap;

use prost::Message;
use ttl_live_events::{
    decode_event, decode_event_envelope, method, EventSupport, LiveEvent, NormalizationStatus,
    MAX_COHOST_LAYOUT_SPOTS_PER_EVENT, MAX_GIFT_TRAY_COLORS_PER_EVENT,
    MAX_GIFT_VIDEO_RESOURCES_PER_EVENT,
};
use ttl_live_proto::messages::common::Text;
use ttl_live_proto::messages::{
    BattleGameplayChallengeInfo, BattleGameplayIceShowdownInfo, CompetitionBizCommon,
    CompetitionContent, CompetitionTeamInfo, WebcastBattleGameplayMessage,
    WebcastCohostLayoutUpdateMessage, WebcastCompetitionContributorMessage,
    WebcastCompetitionMessage, WebcastGiftMessage, WebcastLikeMessage, WebcastLinkMicBattle,
};
use ttl_live_proto::webcast::chatroom::model::interact::{
    GiftGalleryBadgeInfo, GiftGalleryBadgeSection, LinkMicGiftGalleryDisplayText,
};
use ttl_live_proto::webcast::im::WebcastSystemMessage;
use ttl_live_proto::webcast::linkmic::common::{LayoutData, LayoutState, SpotInfo};
use ttl_live_proto::webcast::model::base::emoji::{EmoteModel, EmoteWithIndex};
use ttl_live_proto::webcast::model::base::user::User;
use ttl_live_proto::webcast::model::base::ImageModel;
use ttl_live_proto::webcast::model::gift::assets::{AssetsModel, ResourceModel, VideoResource};
use ttl_live_proto::webcast::model::gift::model::{
    AssetBundle, GiftColorInfo, GiftEffect, GiftEffectCrossScreenStickerSpec, GiftEffectLynxSpec,
    GiftEffectPrefabSpec, GiftEffectSerialSpec, GiftEffectSpecs, GiftEffectStreamSpec,
    LokiExtraContent, MatchInfo, PrefabBundle,
};
use ttl_live_proto::webcast::model::live::r#match::LeagueScoreInfo;
use ttl_live_proto::webcast::model::{Gift, GiftTrayInfo};
use ttl_sign_core::proto::Writer;

fn user(id: i64) -> User {
    User {
        id,
        nickname: format!("user{id}"),
        display_id: format!("u{id}"),
        ..Default::default()
    }
}

fn text(pattern: &str) -> Text {
    Text {
        default_pattern: pattern.to_owned(),
        ..Default::default()
    }
}

fn image(url: &str) -> ImageModel {
    ImageModel {
        url_list: vec![url.to_owned()],
        ..Default::default()
    }
}

#[test]
fn vendored_methods_have_descriptors_and_digg_stays_descriptor_less() {
    for name in [
        "WebcastCohostLayoutUpdateMessage",
        "WebcastBattleGameplayMessage",
        "WebcastCompetitionMessage",
        "WebcastCompetitionContributorMessage",
    ] {
        let schema = ttl_live_proto::schema_for_method(name)
            .unwrap_or_else(|| panic!("{name} must resolve from the vendored descriptor"));
        assert_eq!(schema.name, format!("webcast.model.message.{name}"));
    }
    // Digg deliberately has no descriptor: it is routed by method name.
    assert!(ttl_live_proto::schema_for_method(method::DIGG).is_none());
}

#[test]
fn raw_wire_is_never_counted_as_normalized() {
    let wire = decode_event_envelope("WebcastFutureMessage", 1, false, &[8, 42]);
    assert_eq!(wire.normalization_status, NormalizationStatus::RawWire);
    assert!(wire.event.is_wire());
    assert!(wire.normalized().is_none());
    assert_eq!(wire.support(), EventSupport::Raw);

    let chat_payload = Writer::new().str_field(3, "hi").clone().finish();
    let chat = decode_event_envelope(method::CHAT, 1, false, &chat_payload);
    assert_eq!(chat.normalization_status, NormalizationStatus::Normalized);
    assert!(chat.normalized().is_some());
    assert_eq!(chat.support(), EventSupport::Normalized);
}

#[test]
fn digg_alias_normalizes_as_like() {
    let payload = WebcastLikeMessage {
        count: 5,
        total: 100,
        user: Some(user(42)),
        ..Default::default()
    }
    .encode_to_vec();
    let envelope = decode_event_envelope(method::DIGG, 7, false, &payload);
    assert_eq!(envelope.method(), method::DIGG);
    assert_eq!(
        envelope.normalization_status,
        NormalizationStatus::Normalized
    );
    let LiveEvent::Like(like) = &envelope.event else {
        panic!("expected Like alias, got {:?}", envelope.event);
    };
    assert_eq!(like.count, 5);
    assert_eq!(like.total, 100);
    assert_eq!(like.user.id, 42);
    assert_eq!(envelope.event.method(), method::LIKE);
}

#[test]
fn system_message_normalizes() {
    let payload = WebcastSystemMessage {
        message: "room notice".to_owned(),
        ..Default::default()
    }
    .encode_to_vec();
    let event = decode_event(method::SYSTEM, &payload);
    assert_eq!(
        event,
        LiveEvent::System(ttl_live_events::SystemEvent {
            message: "room notice".to_owned(),
        })
    );
    assert_eq!(event.method(), method::SYSTEM);
    assert_eq!(event.user(), None);
}

#[test]
fn cohost_layout_update_normalizes_layout_and_toast() {
    let spots = (0..40)
        .map(|i| SpotInfo {
            spot_id: i,
            ..Default::default()
        })
        .collect();
    let payload = WebcastCohostLayoutUpdateMessage {
        cross_room_layout: Some(LayoutData {
            layout: Some(LayoutState {
                layout_id: "L1".to_owned(),
                layout_key: "K1".to_owned(),
                ..Default::default()
            }),
            spot_list: spots,
            version: 7,
            group_channel_id: 99,
            ..Default::default()
        }),
        toast_display_text: Some(text("hello toast")),
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::CohostLayoutUpdate(event) = decode_event(method::COHOST_LAYOUT_UPDATE, &payload)
    else {
        panic!("expected cohost layout update");
    };
    assert_eq!(event.toast_display_text, "hello toast");
    let layout = event.cross_room_layout.expect("layout summary");
    assert_eq!(layout.version, 7);
    assert_eq!(layout.group_channel_id, 99);
    assert_eq!(layout.spot_count, 40);
    assert_eq!(layout.spots.len(), MAX_COHOST_LAYOUT_SPOTS_PER_EVENT);
    assert_eq!(layout.layout.expect("layout state").layout_id, "L1");
}

#[test]
fn battle_gameplay_normalizes_modifier_presence() {
    let payload = WebcastBattleGameplayMessage {
        battle_id: 4242,
        gameplay_type: 2,
        update_type: 1,
        ice_showdown_info: Some(BattleGameplayIceShowdownInfo {}),
        is_match_challenge: true,
        challenge_info: Some(BattleGameplayChallengeInfo {}),
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::BattleGameplay(event) = decode_event(method::BATTLE_GAMEPLAY, &payload) else {
        panic!("expected battle gameplay");
    };
    assert_eq!(event.battle_id, 4242);
    assert_eq!(event.gameplay_type, 2);
    assert_eq!(event.update_type, 1);
    assert!(event.has_ice_showdown_info);
    assert!(event.is_match_challenge);
    assert!(!event.has_goofy_effect_info);
    assert!(event.has_challenge_info);
}

#[test]
fn competition_normalizes_oneof_blocks_and_layout() {
    use ttl_live_proto::messages::webcast_competition_message::Content;
    let payload = WebcastCompetitionMessage {
        r#type: 3,
        biz_common: Some(CompetitionBizCommon {}),
        content: Some(Content::Initiate(CompetitionContent {})),
        cross_room_layout: Some(LayoutData {
            version: 1,
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::Competition(event) = decode_event(method::COMPETITION, &payload) else {
        panic!("expected competition");
    };
    assert_eq!(event.competition_type, 3);
    assert!(event.has_biz_common);
    assert_eq!(event.content_block.as_deref(), Some("initiate"));
    assert_eq!(event.content_field_number, Some(100));
    assert_eq!(event.cross_room_layout.expect("layout").version, 1);

    let payload = WebcastCompetitionMessage {
        content: Some(Content::BeansAvatar(CompetitionContent {})),
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::Competition(event) = decode_event(method::COMPETITION, &payload) else {
        panic!("expected competition");
    };
    assert_eq!(event.content_block.as_deref(), Some("beans_avatar"));
    assert_eq!(event.content_field_number, Some(110));
    assert!(!event.has_biz_common);
    assert!(event.cross_room_layout.is_none());
}

#[test]
fn competition_contributor_normalizes() {
    let payload = WebcastCompetitionContributorMessage {
        battle_type: 4,
        channel: 987,
        competition: Some(CompetitionContent {}),
        team_infos: vec![CompetitionTeamInfo {}, CompetitionTeamInfo {}],
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::CompetitionContributor(event) =
        decode_event(method::COMPETITION_CONTRIBUTOR, &payload)
    else {
        panic!("expected competition contributor");
    };
    assert_eq!(event.battle_type, 4);
    assert_eq!(event.channel, 987);
    assert!(event.has_competition);
    assert_eq!(event.team_info_count, 2);
}

#[test]
fn link_mic_battle_exposes_league_maps_sorted() {
    let mut league_info_map = HashMap::new();
    league_info_map.insert(
        9,
        GiftGalleryBadgeInfo {
            league_name: "Nine".to_owned(),
            background_color: "#111111".to_owned(),
            league_info: Some(GiftGalleryBadgeSection {
                should_show: true,
                display_text: Some(LinkMicGiftGalleryDisplayText {
                    content: "nine league".to_owned(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    league_info_map.insert(
        3,
        GiftGalleryBadgeInfo {
            league_name: "Three".to_owned(),
            ..Default::default()
        },
    );
    let mut league_score_info_map = HashMap::new();
    league_score_info_map.insert(
        9,
        LeagueScoreInfo {
            estimated_score: 42,
            is_activity_period: true,
            content_text: Some(text("score!")),
            left_icon: Some(image("https://cdn.example/left.webp")),
            ..Default::default()
        },
    );
    let payload = WebcastLinkMicBattle {
        battle_id: 77,
        league_info_map,
        league_score_info_map,
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::LinkMicBattle(event) = decode_event(method::LINK_MIC_BATTLE, &payload) else {
        panic!("expected link mic battle");
    };
    assert_eq!(event.league_infos.len(), 2);
    assert_eq!(event.league_infos[0].key, 3);
    assert_eq!(event.league_infos[1].key, 9);
    assert_eq!(event.league_infos[1].league_name, "Nine");
    assert!(event.league_infos[1].league_should_show);
    assert_eq!(event.league_infos[1].league_display_text, "nine league");
    assert_eq!(event.league_score_infos.len(), 1);
    assert_eq!(event.league_score_infos[0].estimated_score, 42);
    assert!(event.league_score_infos[0].is_activity_period);
    assert_eq!(event.league_score_infos[0].content_text, "score!");
    assert_eq!(
        event.league_score_infos[0].left_icon_url.as_deref(),
        Some("https://cdn.example/left.webp")
    );
}

#[test]
fn emote_additive_fields_without_splice() {
    use ttl_live_proto::messages::WebcastChatMessage;
    let payload = WebcastChatMessage {
        content: "a [x] b".to_owned(),
        user: Some(user(42)),
        emotes: vec![EmoteWithIndex {
            index: 2,
            emote: Some(EmoteModel {
                emote_id: "88".to_owned(),
                uuid: "uuid-1".to_owned(),
                audit_status: 1,
                emote_scene: 2,
                emote_type: 1,
                image: Some(ImageModel {
                    url_list: vec!["https://cdn.example/e.webp".to_owned()],
                    uri: "tos/emote/e".to_owned(),
                    height: 64,
                    width: 32,
                    is_animated: true,
                    ..Default::default()
                }),
                ..Default::default()
            }),
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let LiveEvent::Chat(chat) = decode_event(method::CHAT, &payload) else {
        panic!("expected chat");
    };
    assert_eq!(chat.comment, "a [x] b", "index never splices text");
    assert_eq!(chat.emotes.len(), 1);
    let emote = &chat.emotes[0];
    assert_eq!(emote.index, Some(2));
    assert_eq!(emote.uuid.as_deref(), Some("uuid-1"));
    assert_eq!(emote.audit_status, Some(1));
    assert_eq!(emote.emote_scene, Some(2));
    assert_eq!(emote.image_height, Some(64));
    assert_eq!(emote.image_width, Some(32));
    assert_eq!(emote.image_uri.as_deref(), Some("tos/emote/e"));
    assert_eq!(emote.image_is_animated, Some(true));
    let value = serde_json::to_value(LiveEvent::Chat(chat)).unwrap();
    let emote_json = &value["emotes"][0];
    assert_eq!(emote_json["uuid"], "uuid-1");
    assert_eq!(emote_json["auditStatus"], 1);
    assert_eq!(emote_json["emoteScene"], 2);
    assert_eq!(emote_json["imageHeight"], 64);
    assert_eq!(emote_json["imageWidth"], 32);
    assert_eq!(emote_json["imageUri"], "tos/emote/e");
    assert_eq!(emote_json["imageIsAnimated"], true);
}

fn gift_event(payload: &[u8]) -> ttl_live_events::GiftEvent {
    let LiveEvent::Gift(gift) = decode_event(method::GIFT, payload) else {
        panic!("expected gift");
    };
    *gift
}

#[test]
fn gift_additive_fields_asset_tray_match_and_specs() {
    let valid_md5 = "0123456789abcdef0123456789abcdef".to_owned();
    let videos: Vec<VideoResource> = (0..10)
        .map(|i| VideoResource {
            video_type_name: format!("v{i}"),
            video_url: Some(ResourceModel {
                url_list: if i == 0 {
                    vec![
                        "javascript:bad".to_owned(),
                        "https://cdn.example/v0.webm".to_owned(),
                    ]
                } else {
                    vec![format!("https://cdn.example/v{i}.webm")]
                },
                ..Default::default()
            }),
            video_md5: if i == 0 {
                valid_md5.clone()
            } else {
                "not-hex".to_owned()
            },
        })
        .collect();
    let payload = WebcastGiftMessage {
        gift_id: 1,
        fan_ticket_count: 12,
        group_count: 3,
        repeat_count: 2,
        group_id: 55,
        user: Some(user(42)),
        to_user: Some(user(43)),
        color_id: 9,
        is_first_sent: true,
        display_duration_ms: 6000,
        tray_display_text: Some(text("tray!")),
        tray_info: Some(GiftTrayInfo {
            can_mirror: true,
            tray_dynamic_img: Some(image("https://cdn.example/tray.webp")),
            tray_normal_bg_color: (0..10).map(|i| format!("#c{i}")).collect(),
            right_tag_text: Some(text("tag")),
            tray_name_text_color: "#ffffff".to_owned(),
            ..Default::default()
        }),
        match_info: Some(MatchInfo {
            critical: 100,
            effect_card_in_use: true,
            multiplier_value: 2,
            ..Default::default()
        }),
        gift: Some(Gift {
            name: "Rose".to_owned(),
            r#type: 2,
            duration: 4500,
            diamond_count: 1,
            primary_effect_id: 777,
            color_infos: vec![
                GiftColorInfo {
                    color_id: 1,
                    color_effect_id: 111,
                    ..Default::default()
                },
                GiftColorInfo {
                    color_id: 9,
                    color_effect_id: 888,
                    ..Default::default()
                },
            ],
            image: Some(image("https://cdn.example/rose.webp")),
            ..Default::default()
        }),
        asset: Some(AssetsModel {
            resource_uri: "tos/gift/x.zip".to_owned(),
            resource_url: Some(ResourceModel {
                url_list: vec![
                    "data:text/plain,evil".to_owned(),
                    "https://cdn.example/a.zip".to_owned(),
                ],
                ..Default::default()
            }),
            md5: "ABCDEF0123456789ABCDEF0123456789".to_owned(),
            resource_type: 7,
            size: 12345,
            loki_content: Some(LokiExtraContent {
                gift_duration: 4000,
                ..Default::default()
            }),
            video_resource_list: videos,
            ..Default::default()
        }),
        asset_bundle: Some(AssetBundle {
            assets: vec![AssetsModel::default(), AssetsModel::default()],
            prefab_bundle: Some(PrefabBundle {
                prefab_effect_ids: vec![11, 22],
            }),
            stream_effect_spec: Some(GiftEffectStreamSpec {
                basic_asset_id: 55,
                extra_asset_ids: vec![66, 77],
            }),
        }),
        gift_effect: Some(GiftEffect {
            assets: vec![AssetsModel::default()],
            specs: Some(GiftEffectSpecs {
                cross_screen_sticker: Some(GiftEffectCrossScreenStickerSpec::default()),
                lynx: Some(GiftEffectLynxSpec {
                    asset_ids: vec![2001],
                }),
                prefab: Some(GiftEffectPrefabSpec {
                    template_asset_id: 1001,
                    prefab_asset_ids: vec![1002],
                }),
                serial_spec: Some(GiftEffectSerialSpec::default()),
                stream_effect_spec: Some(GiftEffectStreamSpec {
                    basic_asset_id: 3001,
                    extra_asset_ids: vec![3002],
                }),
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec();
    let gift = gift_event(&payload);
    assert_eq!(gift.gift_type, Some(2));
    assert_eq!(gift.duration, Some(4500));
    assert_eq!(gift.primary_effect_id, Some(777));
    assert_eq!(gift.color_id, Some(9));
    assert_eq!(gift.color_effect_id, Some(888));
    assert_eq!(gift.to_user.expect("to_user").id, 43);
    assert_eq!(gift.group_count, Some(3));
    assert_eq!(gift.fan_ticket_count, Some(12));
    assert_eq!(gift.is_first_sent, Some(true));
    assert_eq!(gift.display_duration_ms, Some(6000));
    assert_eq!(gift.tray_display_text.as_deref(), Some("tray!"));
    let tray = gift.tray.expect("tray");
    assert!(tray.can_mirror);
    assert_eq!(
        tray.tray_dynamic_img_url.as_deref(),
        Some("https://cdn.example/tray.webp")
    );
    assert_eq!(
        tray.tray_normal_bg_color.len(),
        MAX_GIFT_TRAY_COLORS_PER_EVENT
    );
    assert_eq!(tray.right_tag_text, "tag");
    let matched = gift.match_info.expect("match_info");
    assert_eq!(matched.critical, 100);
    assert!(matched.effect_card_in_use);
    assert_eq!(matched.multiplier_value, 2);
    let asset = gift.gift_asset.expect("gift_asset");
    assert_eq!(asset.resource_uri.as_deref(), Some("tos/gift/x.zip"));
    assert_eq!(
        asset.resource_url.as_deref(),
        Some("https://cdn.example/a.zip")
    );
    assert_eq!(
        asset.md5.as_deref(),
        Some("ABCDEF0123456789ABCDEF0123456789")
    );
    assert_eq!(asset.resource_type, 7);
    assert_eq!(asset.size, 12345);
    assert_eq!(asset.gift_duration, Some(4000));
    assert_eq!(asset.video_resource_count, 10);
    assert_eq!(
        asset.video_resources.len(),
        MAX_GIFT_VIDEO_RESOURCES_PER_EVENT
    );
    assert_eq!(
        asset.video_resources[0].url.as_deref(),
        Some("https://cdn.example/v0.webm")
    );
    assert_eq!(
        asset.video_resources[0].md5.as_deref(),
        Some(valid_md5.as_str())
    );
    assert_eq!(asset.video_resources[1].md5, None, "non-hex md5 dropped");
    let bundle = gift.asset_bundle.expect("asset_bundle");
    assert_eq!(bundle.asset_count, 2);
    assert_eq!(bundle.prefab_effect_ids, vec![11, 22]);
    assert_eq!(bundle.stream_basic_asset_id, Some(55));
    assert_eq!(bundle.stream_extra_asset_ids, vec![66, 77]);
    let effect = gift.gift_effect.expect("gift_effect");
    assert_eq!(effect.asset_count, 1);
    assert!(effect.has_specs && effect.has_cross_screen_sticker && effect.has_serial_spec);
    assert_eq!(effect.prefab_template_asset_id, Some(1001));
    assert_eq!(effect.prefab_asset_ids, vec![1002]);
    assert_eq!(effect.lynx_asset_ids, vec![2001]);
    assert_eq!(effect.stream_basic_asset_id, Some(3001));
    assert_eq!(effect.stream_extra_asset_ids, vec![3002]);
}

#[test]
fn gift_color_resolution_falls_back_to_primary() {
    let payload = WebcastGiftMessage {
        gift_id: 1,
        color_id: 9,
        gift: Some(Gift {
            primary_effect_id: 777,
            color_infos: vec![GiftColorInfo {
                color_id: 1,
                color_effect_id: 111,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec();
    let gift = gift_event(&payload);
    assert_eq!(gift.color_id, Some(9));
    assert_eq!(gift.color_effect_id, Some(777));
    assert_eq!(gift.primary_effect_id, Some(777));
}

#[test]
fn gift_absent_additive_fields_keep_legacy_json() {
    let payload = WebcastGiftMessage {
        gift_id: 1,
        repeat_count: 1,
        gift: Some(Gift {
            name: "Rose".to_owned(),
            diamond_count: 1,
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec();
    let event = decode_event(method::GIFT, &payload);
    let value = serde_json::to_value(&event).unwrap();
    for key in [
        "gift_type",
        "duration",
        "primary_effect_id",
        "color_id",
        "color_effect_id",
        "to_user",
        "group_count",
        "fan_ticket_count",
        "is_first_sent",
        "display_duration_ms",
        "tray_display_text",
        "tray",
        "match_info",
        "gift_asset",
        "asset_bundle",
        "gift_effect",
    ] {
        assert!(value.get(key).is_none(), "{key} must stay omitted: {value}");
    }
    assert_eq!(value["gift_name"], "Rose");
}
