//! Coverage matrix against the Studio 1.42.0 enum universe (413 wire
//! names, names only — see enum413.txt). A name is *normalized* when an
//! empty payload dispatches to a typed normaliser, *schema-only* when a
//! descriptor exists without a normaliser, and *absent* when neither
//! holds (those stay on the structural Wire representation). After the
//! second vendoring pass the matrix must read 83 / 0 / 330; vendoring a
//! further enum method must move this test deliberately, never silently.
use std::collections::BTreeSet;

use ttl_live_events::{decode_event_envelope, NormalizationStatus as Status};

const ENUM413: &str = include_str!("enum413.txt");

#[test]
fn enum_universe_coverage_matrix() {
    let names: Vec<&str> = ENUM413
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert_eq!(names.len(), 413, "enum universe fixture");
    let unique: BTreeSet<&&str> = names.iter().collect();
    assert_eq!(unique.len(), 413, "enum universe names must be unique");

    let mut normalized: Vec<&str> = Vec::new();
    let mut schema_only: Vec<&str> = Vec::new();
    let mut absent: Vec<&str> = Vec::new();
    for name in &names {
        let envelope = decode_event_envelope(name, 0, false, &[]);
        if envelope.normalization_status == Status::Normalized {
            normalized.push(name);
        } else if ttl_live_proto::schema_for_method(name).is_some() {
            schema_only.push(name);
        } else {
            absent.push(name);
        }
    }
    assert_eq!(normalized.len(), 83, "normalized in enum: {normalized:?}");
    assert_eq!(schema_only.len(), 0, "schema-only in enum: {schema_only:?}");
    assert_eq!(absent.len(), 330, "absent from enum registry");

    // The ten second-pass methods are part of the 83 (SubCapsule via its
    // enum-derived wire name; the annotation name is an alias).
    for name in [
        "WebcastBindingGiftMessage",
        "WebcastSubscriptionNotifyMessage",
        "WebcastAnchorGetSubQuotaMessage",
        "WebcastSubCapsuleMessage",
        "WebcastGameReqSetGuessMessage",
        "WebcastGameRevenueTipsMessage",
        "WebcastGuessQuestionAuditMessage",
        "WebcastAudienceReserveUserStateMessage",
        "WebcastLiveShowMessage",
        "WebcastPlayTogetherMessage",
    ] {
        assert!(normalized.contains(&name), "{name} must normalize");
        assert!(
            ttl_live_proto::schema_for_method(name).is_some(),
            "{name} must have a descriptor"
        );
    }
}
