//! Bounded summaries of additional Studio messages. Unknown enum codes stay numeric.
//! Detailed and unmodeled fields are available on the original envelope.
use std::collections::BTreeMap;

use prost::Message;
use serde::{Deserialize, Serialize};
use ttl_live_proto::messages as pb;

use crate::normalize::{emote_image_url_from, room_notify_summary, text_string};
use crate::{EventUser, GiftEvent, LiveEvent, RoomNotifySummary};

/// Maximum list length for a Studio summary. Counts refer to the complete input.
pub const MAX_STUDIO_ITEMS: usize = 64;
/// Limit each feature's properties before exposing them to the renderer.
pub const MAX_FEATURE_PROPERTIES: usize = 32;
/// Limit each `GameRevenueTips` extra entry before exposing it to the
/// renderer. The unique-key count stays on the event next to the map.
pub const MAX_EXTRA_ENTRIES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentTrayEvent {
    pub content: String,
    pub content_type: i64,
    pub count: i64,
    pub chat_time: i64,
    pub tray_id: i64,
}

pub(crate) fn comment_tray(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastCommentTrayMessage::decode(bytes)?;
    Ok(LiveEvent::CommentTray(CommentTrayEvent {
        content: m.content,
        content_type: m.content_type,
        count: m.count,
        chat_time: m.chat_time,
        tray_id: m.tray_id,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameServerFeature {
    pub id: i32,
    pub value: String,
    pub property_count: usize,
    pub value_map: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameServerFeatureEvent {
    pub feature_count: usize,
    pub features: Vec<GameServerFeature>,
}

pub(crate) fn game_server_feature(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGameServerFeatureMessage::decode(bytes)?;
    Ok(LiveEvent::GameServerFeature(GameServerFeatureEvent {
        feature_count: m.all_features.len(),
        features: m
            .all_features
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|f| {
                // Prost's HashMap iteration order differs across decodes. Cap only after sorting.
                let mut properties: Vec<_> = f.value_map.into_iter().collect();
                properties.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                GameServerFeature {
                    id: f.id,
                    value: f.value,
                    property_count: properties.len(),
                    value_map: properties
                        .into_iter()
                        .take(MAX_FEATURE_PROPERTIES)
                        .collect(),
                }
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareRevenue {
    pub version: i64,
    pub value: i64,
    pub ratio: Option<i64>,
}

/// The legacy and structured updates can coexist and have independent versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateShareRevenueNoticeEvent {
    pub room_id: i64,
    pub legacy: Option<ShareRevenue>,
    pub structured: Option<ShareRevenue>,
}

pub(crate) fn update_share_revenue_notice(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastUpdateShareRevenueNoticeMessage::decode(bytes)?;
    Ok(LiveEvent::UpdateShareRevenueNotice(
        UpdateShareRevenueNoticeEvent {
            room_id: m.room_id,
            legacy: m.update_share_revenue_content.map(|c| ShareRevenue {
                version: c.version,
                value: c.value,
                ratio: None,
            }),
            structured: m.update_share_revenue_struct_content.map(|c| ShareRevenue {
                version: c.version,
                value: c.share_revenue_value,
                ratio: Some(c.share_revenue_ratio),
            }),
        },
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivilegeAdvanceEvent {
    pub scene: String,
    pub sub_type: String,
    pub notify: Option<RoomNotifySummary>,
    pub priority: Option<i32>,
    pub duration: Option<i64>,
    pub left_icon_url: Option<String>,
    pub right_icon_url: Option<String>,
    pub background_url: Option<String>,
}

pub(crate) fn privilege_advance(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastPrivilegeAdvanceMessage::decode(bytes)?;
    Ok(LiveEvent::PrivilegeAdvance(Box::new(
        PrivilegeAdvanceEvent {
            scene: m.scene,
            sub_type: m.sub_type,
            notify: m.notify.as_ref().map(room_notify_summary),
            priority: m.control.as_ref().map(|c| c.priority),
            duration: m.control.map(|c| c.duration),
            left_icon_url: m.left_icon.as_ref().and_then(emote_image_url_from),
            right_icon_url: m.right_icon.as_ref().and_then(emote_image_url_from),
            background_url: m.background.as_ref().and_then(emote_image_url_from),
        },
    )))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalizedSummary {
    pub language: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSummaryEvent {
    pub scene: String,
    pub show_at_first: bool,
    pub icon_url: Option<String>,
    pub title: String,
    pub summary_count: usize,
    pub summaries: Vec<LocalizedSummary>,
    pub require_stay: bool,
    pub stay_duration_ms: i64,
}

pub(crate) fn ai_summary(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastAiSummaryMessage::decode(bytes)?;
    Ok(LiveEvent::AiSummary(AiSummaryEvent {
        scene: m.scene,
        show_at_first: m.show_at_first,
        icon_url: m.icon.as_ref().and_then(emote_image_url_from),
        title: text_string(m.title.as_ref()),
        summary_count: m.multi_lang_summary_list.len(),
        summaries: m
            .multi_lang_summary_list
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|c| LocalizedSummary {
                language: c.language,
                content: c.content,
            })
            .collect(),
        require_stay: m.require_stay,
        stay_duration_ms: m.stay_duration_ms,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSummary {
    pub board_id: String,
    pub biz_type: String,
    pub sub_biz_type: String,
    pub template_id: String,
    pub priority: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostBoardEvent {
    pub current_board_id: String,
    pub version: i64,
    pub board_style: i32,
    pub foldable: bool,
    pub alignment: Option<i32>,
    pub margin_top: Option<i64>,
    pub board_count: usize,
    pub boards: Vec<BoardSummary>,
}

pub(crate) fn host_board(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastHostBoardMessage::decode(bytes)?
        .board
        .unwrap_or_default();
    Ok(LiveEvent::HostBoard(HostBoardEvent {
        current_board_id: m.cur_board_id,
        version: m.version,
        board_style: m.board_style,
        foldable: m.foldable,
        alignment: m.position.as_ref().map(|p| p.alignment),
        margin_top: m.position.map(|p| p.margin_top),
        board_count: m.host_board_list.len(),
        boards: m
            .host_board_list
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|b| BoardSummary {
                board_id: b.board_id,
                biz_type: b.biz_type,
                sub_biz_type: b.sub_biz_type,
                template_id: b.template_id,
                priority: b.priority,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotRoomState {
    pub reason: i32,
    pub enter_ts: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotRoomEvent {
    pub business: String,
    pub room_id: i64,
    pub is_hot: bool,
    pub action: i32,
    pub reason: i32,
    pub timestamp: u64,
    pub state_count: usize,
    pub states: Vec<HotRoomState>,
}

pub(crate) fn hot_room(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastHotRoomMessage::decode(bytes)?
        .data
        .unwrap_or_default();
    Ok(LiveEvent::HotRoom(HotRoomEvent {
        business: m.business,
        room_id: m.room_id,
        is_hot: m.is_hot,
        action: m.action,
        reason: m.reason,
        timestamp: m.timestamp,
        state_count: m.hot_room_state.len(),
        states: m
            .hot_room_state
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|s| HotRoomState {
                reason: s.reason,
                enter_ts: s.enter_ts,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamStatusChange {
    pub stream_id: i64,
    pub pre_status: i32,
    pub cur_status: i32,
    pub change_timestamp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamStatusEvent {
    pub stream_count: usize,
    pub streams: Vec<StreamStatusChange>,
}

pub(crate) fn stream_status(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastStreamStatusMessage::decode(bytes)?;
    Ok(LiveEvent::StreamStatus(StreamStatusEvent {
        stream_count: m.streams.len(),
        streams: m
            .streams
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|s| StreamStatusChange {
                stream_id: s.stream_id,
                pre_status: s.pre_status,
                cur_status: s.cur_status,
                change_timestamp: s.change_timestamp,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftGalleryEvent {
    pub user: EventUser,
    pub to_user: Option<EventUser>,
    pub msg_type: i32,
    pub all_sponsored: bool,
    pub lighted_up_gift_id: Option<i64>,
    pub high_value: Option<bool>,
    pub gift_name: Option<String>,
}

pub(crate) fn gift_gallery(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGiftGalleryMessage::decode(bytes)?;
    Ok(LiveEvent::GiftGallery(Box::new(GiftGalleryEvent {
        user: EventUser::normalize(m.user.as_ref()),
        to_user: m.to_user.as_ref().map(|u| EventUser::normalize(Some(u))),
        msg_type: m.msg_type,
        all_sponsored: m.all_sponsored,
        lighted_up_gift_id: m.gift_info.as_ref().map(|g| g.lighted_up_gift_id),
        high_value: m.gift_info.as_ref().map(|g| g.high_value),
        gift_name: m.gift_info.and_then(|g| g.gift).map(|g| g.name),
    })))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FansEvent {
    pub user: EventUser,
    pub event_type: i32,
    pub level: Option<i64>,
    pub score: Option<i64>,
    pub is_super_fan: Option<bool>,
    pub upgraded_level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance_guidance: Option<Box<FansGuidance>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FansGuidance {
    pub guidance_type: i32,
    pub text: String,
    pub icon_url: Option<String>,
    pub container_text: Option<String>,
    pub has_link: bool,
    pub extra_count: usize,
}

pub(crate) fn fans_event(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastFansEventMessage::decode(bytes)?;
    Ok(LiveEvent::Fans(FansEvent {
        user: EventUser::normalize(m.user.as_ref()),
        event_type: m.event_type,
        level: m.fans_level_info.as_ref().map(|f| f.level),
        score: m.fans_level_info.as_ref().map(|f| f.score),
        is_super_fan: m.fans_level_info.map(|f| f.is_super_fan),
        upgraded_level: m.fans_level_upgrade_info.map(|f| f.level),
        entrance_guidance: m
            .data
            .and_then(|data| data.entrance_guidance_data)
            .map(|g| {
                let container = g.entrance_guidance_container;
                Box::new(FansGuidance {
                    guidance_type: g.guidance_type,
                    text: text_string(g.text.as_ref()),
                    icon_url: g.icon.as_ref().and_then(emote_image_url_from),
                    container_text: container
                        .as_ref()
                        .and_then(|c| c.text.as_ref())
                        .map(|t| text_string(Some(t))),
                    has_link: container.as_ref().is_some_and(|c| !c.schema.is_empty()),
                    extra_count: container.as_ref().map_or(0, |c| c.extra.len()),
                })
            }),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorToolModificationEvent {
    pub room_id: i64,
    pub user_id: i64,
    pub effect_id: i64,
    pub name: String,
    pub resource_id: String,
    pub modification_type: i32,
    pub start_time: i64,
    pub end_time: i64,
    pub duration: i64,
    pub scene: String,
    pub status: i64,
}

pub(crate) fn anchor_tool_modification(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastAnchorToolModificationMessage::decode(bytes)?
        .modification
        .unwrap_or_default();
    Ok(LiveEvent::AnchorToolModification(
        AnchorToolModificationEvent {
            room_id: m.room_id,
            user_id: m.user_id,
            effect_id: m.effect_id,
            name: m.name,
            resource_id: m.resource_id,
            modification_type: m.modification_type,
            start_time: m.start_time,
            end_time: m.end_time,
            duration: m.duration,
            scene: m.scene,
            status: m.status,
        },
    ))
}

fn guess_title(title: Option<pb::GuessText>) -> String {
    let Some(t) = title else { return String::new() };
    let display = text_string(t.display_text.as_ref());
    if display.is_empty() {
        t.desc
    } else {
        display
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameGuessPinCardEvent {
    pub round_id: String,
    pub title: String,
    pub duration: i64,
    pub end_timestamp: String,
    pub pin_card_type: i32,
    pub is_auto_pin: bool,
}

pub(crate) fn game_guess_pin_card(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGameGuessPinCardMessage::decode(bytes)?
        .view
        .unwrap_or_default();
    Ok(LiveEvent::GameGuessPinCard(GameGuessPinCardEvent {
        round_id: m.round_id_str,
        title: guess_title(m.guess_title),
        duration: m.duration,
        end_timestamp: m.end_timestamp_str,
        pin_card_type: m.pin_card_type,
        is_auto_pin: m.is_auto_pin,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameGuessToastEvent {
    pub round_id: String,
    pub show_type: bool,
    pub option_id: String,
    pub title_key: String,
    pub result_key: String,
    pub rank: String,
    pub dismiss_seconds: i64,
}

pub(crate) fn game_guess_toast(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGameGuessToastMessage::decode(bytes)?;
    Ok(LiveEvent::GameGuessToast(GameGuessToastEvent {
        round_id: m.round_id_str,
        show_type: m.show_type,
        option_id: m.option_id_str,
        title_key: m.title_starling_key,
        result_key: m.result_starling_key,
        rank: m.show_rank_str,
        dismiss_seconds: m.diss_miss_seconds,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessWidgetSummary {
    pub version_id: i64,
    pub round_id: String,
    pub title: String,
    pub status: i32,
    pub win_option: String,
    pub corrected_option: String,
    pub total_bet_members: i64,
    pub end_time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameGuessWidgetsEvent {
    pub widget_count: usize,
    pub widgets: Vec<GuessWidgetSummary>,
}

pub(crate) fn game_guess_widgets(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let widgets = pb::WebcastGameGuessWidgetsMessage::decode(bytes)?
        .guess_widgets
        .unwrap_or_default()
        .guess_widgets;
    Ok(LiveEvent::GameGuessWidgets(GameGuessWidgetsEvent {
        widget_count: widgets.len(),
        widgets: widgets
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|w| {
                let r = w.guess_round.unwrap_or_default();
                GuessWidgetSummary {
                    version_id: w.version_id,
                    round_id: r.round_id_str,
                    title: guess_title(r.title),
                    status: r.guess_status,
                    win_option: r.win_option,
                    corrected_option: r.corrected_option,
                    total_bet_members: w.total_bet_members,
                    end_time: r.end_time,
                }
            })
            .collect(),
    }))
}

/// A gift bound to a subscription (descriptor `BindingGiftMessage`).
/// The nested gift is normalised with the standalone gift normaliser, as
/// with a pinned message; `None` when no `msg` block arrived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingGiftEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gift: Option<Box<GiftEvent>>,
}

pub(crate) fn binding_gift(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastBindingGiftMessage::decode(bytes)?;
    let gift = m.msg.and_then(|gift_message| {
        let encoded = gift_message.encode_to_vec();
        match crate::normalize::gift(&encoded) {
            Ok(LiveEvent::Gift(gift)) => Some(gift),
            _ => None,
        }
    });
    Ok(LiveEvent::BindingGift(BindingGiftEvent { gift }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscriptionNotifyEvent {
    pub user: EventUser,
    /// Raw `exhibition_type` (descriptor enum: 0 default, 1 fold,
    /// 2 public screen); kept numeric.
    pub exhibition_type: i32,
}

pub(crate) fn subscription_notify(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastSubscriptionNotifyMessage::decode(bytes)?;
    Ok(LiveEvent::SubscriptionNotify(SubscriptionNotifyEvent {
        user: EventUser::normalize(m.user.as_ref()),
        exhibition_type: m.exhibition_type,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorGetSubQuotaEvent {
    pub description: String,
}

pub(crate) fn anchor_get_sub_quota(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastAnchorGetSubQuotaMessage::decode(bytes)?;
    Ok(LiveEvent::AnchorGetSubQuota(AnchorGetSubQuotaEvent {
        description: m.description,
    }))
}

/// Subscription-guide capsule (descriptor key `SubCapsuleMessage`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubCapsuleEvent {
    pub description: String,
    pub btn_name: String,
    pub btn_url: String,
    pub capsule_scene: String,
    pub from_user_id: i64,
}

// Wire-name decision: the 17507 descriptor for key SubCapsuleMessage
// carries annotation name WebcastSubscriptionGuideMessage (the only
// direct wire-name evidence; annotations elsewhere equal the wire
// method), while the interactiveGame enum attests only the short type
// name SubCapsuleMessage and no Webcast-prefixed literal occurs in the
// installed JS. Both method names therefore dispatch here (like the
// Digg alias) and LiveEvent::method() reports the annotation name. Both
// proto layouts are identical, so one decode serves both.
pub(crate) fn sub_capsule(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastSubCapsuleMessage::decode(bytes)?;
    Ok(LiveEvent::SubCapsule(SubCapsuleEvent {
        description: text_string(m.description.as_ref()),
        btn_name: text_string(m.btn_name.as_ref()),
        btn_url: m.btn_url,
        capsule_scene: m.capsule_scene,
        from_user_id: m.from_user_id,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameReqSetGuessEvent {
    pub toast_context: String,
    pub request_cnt_str: String,
    pub limit_supremacy_str: String,
    pub capsule_cnt_str: String,
}

pub(crate) fn game_req_set_guess(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGameReqSetGuessMessage::decode(bytes)?;
    Ok(LiveEvent::GameReqSetGuess(GameReqSetGuessEvent {
        toast_context: text_string(m.toast_context.as_ref()),
        request_cnt_str: m.request_cnt_str,
        limit_supremacy_str: m.limit_supremacy_str,
        capsule_cnt_str: m.capsule_cnt_str,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameActionSummary {
    /// Raw `action_type` enum value; kept numeric.
    pub action_type: i32,
    /// Raw `jump_page` enum value; kept numeric.
    pub jump_page: i32,
    pub follow_user_id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_user: Option<EventUser>,
    pub action_schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRevenueTipButtonSummary {
    /// Raw `jump_page` enum value; kept numeric.
    pub jump_page: i32,
    pub button_text: String,
    pub action_schema: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRevenueTipsEvent {
    pub rule_id: i64,
    pub tips_text: String,
    pub fillin_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fillin_texts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<GameActionSummary>,
    pub priority: i64,
    pub show_duration_inapp: i64,
    pub show_duration_outapp: i64,
    pub button_text: String,
    pub title_text: String,
    /// Number of unique keys in the retained `extra` map before the cap
    /// below. Duplicate wire keys collapse in the decoded HashMap (last
    /// value wins), so this is a unique-key count, not the raw number of
    /// map entries repeated on the wire.
    pub extra_count: usize,
    /// Capped (at most [`MAX_EXTRA_ENTRIES`]) unique-key view of the wire
    /// `extra` map. Duplicate wire keys appear once, with the last value
    /// seen on the wire.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
    pub category_id: String,
    pub button_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<GameRevenueTipButtonSummary>,
}

pub(crate) fn game_revenue_tips(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastGameRevenueTipsMessage::decode(bytes)?;
    // Prost's HashMap iteration order differs across decodes. Sort by key
    // first so the cap keeps the same entries on every decode.
    // Duplicate wire keys already collapsed in `m.extra` (HashMap,
    // last value wins), so the count below is the unique-key count of
    // the retained map, not the raw wire entry count.
    let mut extra_entries: Vec<_> = m.extra.into_iter().collect();
    extra_entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let extra_count = extra_entries.len();
    Ok(LiveEvent::GameRevenueTips(GameRevenueTipsEvent {
        rule_id: m.rule_id,
        tips_text: text_string(m.tips_text.as_ref()),
        fillin_count: m.fillin_text.len(),
        fillin_texts: m.fillin_text.into_iter().take(MAX_STUDIO_ITEMS).collect(),
        action: m.action.map(|a| GameActionSummary {
            action_type: a.action_type,
            jump_page: a.jump_page,
            follow_user_id: a.follow_user_id,
            follow_user: a
                .follow_user_info
                .as_ref()
                .map(|u| EventUser::normalize(Some(u))),
            action_schema: a.action_schema,
        }),
        priority: m.priority,
        show_duration_inapp: m.show_duration_inapp,
        show_duration_outapp: m.show_duration_outapp,
        button_text: text_string(m.button_text.as_ref()),
        title_text: text_string(m.title_text.as_ref()),
        extra_count,
        extra: extra_entries.into_iter().take(MAX_EXTRA_ENTRIES).collect(),
        category_id: m.category_id,
        button_count: m.buttons.len(),
        buttons: m
            .buttons
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|b| GameRevenueTipButtonSummary {
                jump_page: b.jump_page,
                button_text: text_string(b.button_text.as_ref()),
                action_schema: b.action_schema,
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessOptionSummary {
    pub text: String,
    pub serial_num: i64,
    pub option_id_str: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_num: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points_num: Option<i64>,
    // Descriptor field 3 (`bonus_odds`, float) is intentionally not
    // carried: LiveEvent is Eq and floats are not, so the value stays
    // in the retained raw envelope.
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessQuestionAuditEvent {
    /// Descriptor type is int64 despite the `_str` suffix.
    pub template_id_str: i64,
    pub title: String,
    pub game_type_name: String,
    pub audit_status: i64,
    pub audit_detail: i64,
    pub option_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<GuessOptionSummary>,
}

pub(crate) fn guess_question_audit(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let t = pb::WebcastGuessQuestionAuditMessage::decode(bytes)?
        .guess_template
        .unwrap_or_default();
    Ok(LiveEvent::GuessQuestionAudit(GuessQuestionAuditEvent {
        template_id_str: t.template_id_str,
        title: guess_title(t.title),
        game_type_name: t.game_type_name,
        audit_status: t.audit_status,
        audit_detail: t.audit_detail,
        option_count: t.guess_options.len(),
        options: t
            .guess_options
            .into_iter()
            .take(MAX_STUDIO_ITEMS)
            .map(|o| {
                let stats = o.guess_option_stats;
                GuessOptionSummary {
                    text: guess_title(o.text),
                    serial_num: o.serial_num,
                    option_id_str: o.option_id_str,
                    member_num: stats.as_ref().map(|s| s.member_num),
                    points_num: stats.as_ref().map(|s| s.points_num),
                }
            })
            .collect(),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceReserveUserStateEvent {
    pub room_id: i64,
    /// Raw `type` (descriptor `AudienceReserveType`); kept numeric.
    pub reserve_type: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_from_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_user: Option<EventUser>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_from_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_from_user_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reject_from_user_id: Option<i64>,
}

pub(crate) fn audience_reserve_user_state(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastAudienceReserveUserStateMessage::decode(bytes)?;
    Ok(LiveEvent::AudienceReserveUserState(
        AudienceReserveUserStateEvent {
            room_id: m.room_id,
            reserve_type: m.r#type,
            user_id: m.audience_reserve_user_info.as_ref().map(|i| i.user_id),
            reserve_id: m.audience_reserve_user_info.as_ref().map(|i| i.reserve_id),
            reserve_from_user_id: m.audience_reserve_content.as_ref().map(|c| c.from_user_id),
            reserve_user: m
                .audience_reserve_content
                .as_ref()
                .and_then(|c| c.user.as_ref())
                .map(|u| EventUser::normalize(Some(u))),
            cancel_from_user_id: m.audience_cancel_content.as_ref().map(|c| c.from_user_id),
            reply_from_user_id: m.audience_reply_content.as_ref().map(|c| c.from_user_id),
            reject_from_user_id: m.audience_reject_content.as_ref().map(|c| c.from_user_id),
        },
    ))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveShowUserSummary {
    pub user_id: i64,
    pub status: i32,
    pub order: i32,
    pub nickname: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    pub score: i64,
    pub linkmic_id_str: String,
}

fn live_show_user(u: pb::ShowListUser) -> LiveShowUserSummary {
    LiveShowUserSummary {
        user_id: u.user_id,
        status: u.status,
        order: u.order,
        nickname: u.nickname,
        avatar_url: u.avatar_thumb.as_ref().and_then(emote_image_url_from),
        score: u.score,
        linkmic_id_str: u.linkmic_id_str,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveShowContentSummary {
    pub room_id: i64,
    pub channel_id: i64,
    pub show_id: i64,
    pub show_status: i32,
    pub version: i64,
    pub show_create_time: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_per_guest: Option<i64>,
    pub showing_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub showing_users: Vec<LiveShowUserSummary>,
    pub finished_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finished_users: Vec<LiveShowUserSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_user_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveShowOperatorSummary {
    pub user_id: i64,
    /// Raw `operator_type` enum value; kept numeric.
    pub operator_type: i32,
    pub nick_name: String,
    pub display_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveShowEvent {
    /// Raw `message_type` enum value; kept numeric.
    pub message_type: i32,
    /// Raw `show_user_finish_reason` enum value; kept numeric.
    pub show_user_finish_reason: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<LiveShowContentSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<LiveShowOperatorSummary>,
}

pub(crate) fn live_show(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastLiveShowMessage::decode(bytes)?;
    Ok(LiveEvent::LiveShow(LiveShowEvent {
        message_type: m.message_type,
        show_user_finish_reason: m.show_user_finish_reason,
        show: m.show_content.map(|s| LiveShowContentSummary {
            duration_per_guest: s.show_config.as_ref().map(|c| c.duration_per_guest),
            showing_count: s.showing_and_ready_list.len(),
            showing_users: s
                .showing_and_ready_list
                .into_iter()
                .take(MAX_STUDIO_ITEMS)
                .map(live_show_user)
                .collect(),
            finished_count: s.finished_list.len(),
            finished_users: s
                .finished_list
                .into_iter()
                .take(MAX_STUDIO_ITEMS)
                .map(live_show_user)
                .collect(),
            transition_user_id: s.transition_info.as_ref().map(|t| t.user_id),
            room_id: s.room_id,
            channel_id: s.channel_id,
            show_id: s.show_id,
            show_status: s.show_status,
            version: s.version,
            show_create_time: s.show_create_time,
        }),
        operator: m.operator_user_info.map(|o| LiveShowOperatorSummary {
            user_id: o.user_id,
            operator_type: o.operator_type,
            nick_name: o.nick_name,
            display_id: o.display_id,
        }),
    }))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayTogetherBasicSummary {
    pub play_together_id: String,
    pub description: String,
    pub apply_note: String,
    /// Raw `status` enum value; kept numeric.
    pub status: i32,
    /// Raw `apply_limit_type` enum value; kept numeric.
    pub apply_limit_type: i32,
    pub apply_user_num: i64,
    pub is_applying: bool,
    pub creator_id: i64,
    pub creator_nick_name: String,
    pub business_version: i64,
    pub is_open_bulletin_board: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayTogetherMemberSummary {
    pub user_id: String,
    pub nick_name: String,
    pub apply_time: i64,
    pub is_send_gift: bool,
    pub application_id_str: String,
}

fn play_together_member(m: pb::PlayTogetherMember) -> PlayTogetherMemberSummary {
    PlayTogetherMemberSummary {
        user_id: m.user_id,
        nick_name: m.nick_name,
        apply_time: m.apply_time,
        is_send_gift: m.is_send_gift,
        application_id_str: m.application_id_str,
    }
}

fn capped_members(members: Vec<pb::PlayTogetherMember>) -> (usize, Vec<PlayTogetherMemberSummary>) {
    let count = members.len();
    let summaries = members
        .into_iter()
        .take(MAX_STUDIO_ITEMS)
        .map(play_together_member)
        .collect();
    (count, summaries)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayTogetherListChangeSummary {
    pub apply_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apply_members: Vec<PlayTogetherMemberSummary>,
    pub history_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history_members: Vec<PlayTogetherMemberSummary>,
    pub pick_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pick_members: Vec<PlayTogetherMemberSummary>,
    pub service_time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayTogetherPermitSummary {
    /// Raw `permit_type` enum value; kept numeric.
    pub permit_type: i32,
    pub pick_time: i64,
    pub service_time: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayTogetherEvent {
    /// Raw `message_type` enum value; kept numeric.
    pub message_type: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basic_info: Option<PlayTogetherBasicSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_change: Option<PlayTogetherListChangeSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permit_notice: Option<PlayTogetherPermitSummary>,
}

pub(crate) fn play_together(bytes: &[u8]) -> Result<LiveEvent, prost::DecodeError> {
    let m = pb::WebcastPlayTogetherMessage::decode(bytes)?;
    Ok(LiveEvent::PlayTogether(PlayTogetherEvent {
        message_type: m.message_type,
        basic_info: m.basic_info.map(|b| PlayTogetherBasicSummary {
            template_id: b
                .template_info
                .as_ref()
                .filter(|t| !t.template_id.is_empty())
                .map(|t| t.template_id.clone()),
            template_title: b
                .template_info
                .as_ref()
                .filter(|t| !t.title.is_empty())
                .map(|t| t.title.clone()),
            play_together_id: b.play_together_id,
            description: b.description,
            apply_note: b.apply_note,
            status: b.status,
            apply_limit_type: b.apply_limit_type,
            apply_user_num: b.apply_user_num,
            is_applying: b.is_applying,
            creator_id: b.creator_id,
            creator_nick_name: b.creator_nick_name,
            business_version: b.business_version,
            is_open_bulletin_board: b.is_open_bulletin_board,
        }),
        list_change: m.list_change_content.map(|c| {
            let (apply_count, apply_members) = capped_members(c.apply_list_members);
            let (history_count, history_members) = capped_members(c.history_list_members);
            let (pick_count, pick_members) = capped_members(c.pick_list_members);
            PlayTogetherListChangeSummary {
                apply_count,
                apply_members,
                history_count,
                history_members,
                pick_count,
                pick_members,
                service_time: c.service_time,
            }
        }),
        permit_notice: m.permit_notice_content.map(|c| PlayTogetherPermitSummary {
            permit_type: c.permit_type,
            pick_time: c.pick_time,
            service_time: c.service_time,
        }),
    }))
}
