//! Bounded summaries of additional Studio messages. Unknown enum codes stay numeric.
//! Detailed and unmodeled fields are available on the original envelope.
use std::collections::BTreeMap;

use prost::Message;
use serde::{Deserialize, Serialize};
use ttl_live_proto::messages as pb;

use crate::normalize::{emote_image_url_from, room_notify_summary, text_string};
use crate::{EventUser, LiveEvent, RoomNotifySummary};

/// Maximum list length for a Studio summary. Counts refer to the complete input.
pub const MAX_STUDIO_ITEMS: usize = 64;
/// Limit each feature's properties before exposing them to the renderer.
pub const MAX_FEATURE_PROPERTIES: usize = 32;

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
