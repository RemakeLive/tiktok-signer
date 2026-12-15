//! Diagnostics preserve partial events without treating absent proto3 values as proof of completeness.
use crate::{DecodedEvent, SchemaField, SchemaValue};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalizationStatus {
    Normalized,
    /// Bounded structural `LiveEvent::Wire` for descriptor-less methods.
    /// Raw, never counted as normalized.
    RawWire,
    UnsupportedMethod,
    MalformedWire,
    DecodeError,
    PayloadLimit,
    FieldLimit,
    BatchFieldLimit,
    DepthLimit,
    NotRequested,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownField {
    /// Numeric path remains stable when descriptor names change.
    pub path: Vec<u32>,
    pub wire_type: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownEnum {
    pub path: Vec<u32>,
    pub enum_type: &'static str,
    pub number: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventDiagnostics {
    pub normalization: NormalizationStatus,
    pub schema_known: bool,
    pub schema_truncated: bool,
    pub schema_warning: bool,
    pub unknown_fields: Vec<UnknownField>,
    pub unknown_enums: Vec<UnknownEnum>,
    /// Presence observations, not validity requirements. Partial gift repeats are legitimate.
    /// Only inspected top-level fields are reported; a truncated view can hide later fields.
    pub absent_fields: Vec<&'static str>,
    pub presence_complete: bool,
}

/// Bounded, content-free telemetry for captures and long-running consumers.
#[derive(Debug, Default, Serialize)]
pub struct AuditReport {
    pub batches: u64,
    pub events: u64,
    /// All events, including methods excluded by the cardinality bound.
    pub normalization: BTreeMap<NormalizationStatus, u64>,
    /// A subset of raw_wire events cut short by structural retention caps.
    pub truncated_wire: u64,
    pub untracked_methods: u64,
    pub methods: BTreeMap<String, MethodAudit>,
}

/// Aggregate coverage derived purely from [`NormalizationStatus`]
/// counts. This is the reporting channel for any consumer feeding
/// batches through the decoder: percentages come from decoder
/// statuses, never from method-name guesses.
///
/// - `typed`: [`NormalizationStatus::Normalized`]
/// - `raw_wire`: [`NormalizationStatus::RawWire`]
/// - `unsupported`: [`NormalizationStatus::UnsupportedMethod`]
/// - `unknown`: every remaining status (malformed wire, decode
///   errors, payload/field/depth limits and `NotRequested`)
/// - `total`: sum of the four buckets above
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CoverageReport {
    pub typed: u64,
    pub raw_wire: u64,
    pub unsupported: u64,
    pub unknown: u64,
    pub total: u64,
}

impl CoverageReport {
    /// Build from a `NormalizationStatus -> count` map, for example
    /// [`AuditReport::normalization`].
    pub fn from_status_counts(counts: &BTreeMap<NormalizationStatus, u64>) -> Self {
        let mut report = Self::default();
        for (status, count) in counts {
            report.total += count;
            match status {
                NormalizationStatus::Normalized => report.typed += count,
                NormalizationStatus::RawWire => report.raw_wire += count,
                NormalizationStatus::UnsupportedMethod => report.unsupported += count,
                NormalizationStatus::MalformedWire
                | NormalizationStatus::DecodeError
                | NormalizationStatus::PayloadLimit
                | NormalizationStatus::FieldLimit
                | NormalizationStatus::BatchFieldLimit
                | NormalizationStatus::DepthLimit
                | NormalizationStatus::NotRequested => report.unknown += count,
            }
        }
        report
    }

    /// Build from an [`AuditReport`] observed over decoded batches.
    pub fn from_audit_report(report: &AuditReport) -> Self {
        Self::from_status_counts(&report.normalization)
    }

    fn percent(part: u64, total: u64) -> Option<f64> {
        if total == 0 {
            None
        } else {
            Some(part as f64 * 100.0 / total as f64)
        }
    }

    /// Percentage (0.0–100.0) of events that normalized to a typed
    /// event. Returns `None` when `total == 0` (no events observed):
    /// a percentage of nothing is undefined, not 0%.
    pub fn typed_percent(&self) -> Option<f64> {
        Self::percent(self.typed, self.total)
    }

    /// Percentage of structural raw-wire events. `None` when `total == 0`.
    pub fn raw_wire_percent(&self) -> Option<f64> {
        Self::percent(self.raw_wire, self.total)
    }

    /// Percentage of unsupported-method events. `None` when `total == 0`.
    pub fn unsupported_percent(&self) -> Option<f64> {
        Self::percent(self.unsupported, self.total)
    }

    /// Percentage of unknown/failure events. `None` when `total == 0`.
    pub fn unknown_percent(&self) -> Option<f64> {
        Self::percent(self.unknown, self.total)
    }
}

impl std::fmt::Display for CoverageReport {
    /// e.g. `typed 85.47% (1159/1356), raw 14.53% (197/1356), unsupported 0.00% (0/1356), unknown 0.00% (0/1356)`.
    /// A bucket with `total == 0` prints `n/a` instead of a percentage.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn pct(value: Option<f64>) -> String {
            match value {
                Some(value) => format!("{value:.2}%"),
                None => "n/a".to_owned(),
            }
        }
        write!(
            f,
            "typed {} ({}/{}), raw {} ({}/{}), unsupported {} ({}/{}), unknown {} ({}/{})",
            pct(self.typed_percent()),
            self.typed,
            self.total,
            pct(self.raw_wire_percent()),
            self.raw_wire,
            self.total,
            pct(self.unsupported_percent()),
            self.unsupported,
            self.total,
            pct(self.unknown_percent()),
            self.unknown,
            self.total,
        )
    }
}

/// Classify representation parity over a set of candidate batches.
///
/// `total_batches` is every candidate batch file considered and
/// `parity_checked_batches` is how many completed the full
/// representation-parity comparison. Callers maintain
/// `parity_checked_batches <= total_batches`.
///
/// - `"passed"`: `total_batches > 0` and every batch was checked.
/// - `"partial"`: at least one batch was checked, but not all of them.
/// - `"not_evaluated"`: no batch was checked, including when there
///   were no candidate batches at all. Absence of evidence is never
///   reported as a pass.
pub fn representation_parity(total_batches: usize, parity_checked_batches: usize) -> &'static str {
    if total_batches > 0 && parity_checked_batches == total_batches {
        "passed"
    } else if parity_checked_batches > 0 && parity_checked_batches < total_batches {
        "partial"
    } else {
        "not_evaluated"
    }
}

#[derive(Debug, Default, Serialize)]
pub struct MethodAudit {
    pub events: u64,
    /// Counts usable normalized emotes, including those arriving after raw capture retention ends.
    pub emotes: u64,
    pub events_with_emotes: u64,
    pub wire_emote_entries: u64,
    pub incomplete_wire_emote_presence: u64,
    pub normalization: BTreeMap<NormalizationStatus, u64>,
    pub unknown_schema: u64,
    pub truncated_schema: u64,
    pub warnings: u64,
    pub incomplete_presence: u64,
    pub absent_fields: BTreeMap<String, u64>,
    /// Keys are numeric path + wire type; no payload content or participant IDs.
    pub unknown_fields: BTreeMap<String, u64>,
    pub untracked_fields: u64,
    pub unknown_enums: BTreeMap<String, u64>,
    pub untracked_enums: u64,
    pub unclassified_social_actions: BTreeMap<i64, u64>,
    pub untracked_social_actions: u64,
}

impl AuditReport {
    pub fn observe(&mut self, batch: &crate::EventBatch) {
        self.batches += 1;
        self.events += batch.events.len() as u64;
        for event in &batch.events {
            *self
                .normalization
                .entry(event.normalization_status)
                .or_default() += 1;
            self.truncated_wire += u64::from(matches!(
                event.event,
                crate::LiveEvent::Wire {
                    truncated: true,
                    ..
                }
            ));
            // Do not let future methods or gigantic method names grow telemetry without bound.
            if event.method().len() > 256
                || (!self.methods.contains_key(event.method()) && self.methods.len() >= 256)
            {
                self.untracked_methods += 1;
                continue;
            }
            let method = self.methods.entry(event.method().to_owned()).or_default();
            let diagnostics = event.diagnostics();
            method.events += 1;
            let emotes = match &event.event {
                crate::LiveEvent::Chat(chat) => chat.emotes.len(),
                crate::LiveEvent::EmoteChat(chat) => chat.emotes.len(),
                _ => 0,
            };
            method.emotes += emotes as u64;
            method.events_with_emotes += u64::from(emotes > 0);
            if let Some((entries, complete)) = event.wire_emote_entries() {
                method.wire_emote_entries += entries as u64;
                method.incomplete_wire_emote_presence += u64::from(!complete);
            }
            *method
                .normalization
                .entry(diagnostics.normalization)
                .or_default() += 1;
            method.unknown_schema += u64::from(!diagnostics.schema_known);
            method.truncated_schema += u64::from(diagnostics.schema_truncated);
            method.warnings += u64::from(diagnostics.schema_warning);
            method.incomplete_presence += u64::from(!diagnostics.presence_complete);
            if let crate::LiveEvent::Social(social) = &event.event {
                if matches!(
                    social.classify().kind,
                    crate::SocialKind::Other | crate::SocialKind::Unknown
                ) {
                    if method
                        .unclassified_social_actions
                        .contains_key(&social.action)
                        || method.unclassified_social_actions.len() < 128
                    {
                        *method
                            .unclassified_social_actions
                            .entry(social.action)
                            .or_default() += 1;
                    } else {
                        method.untracked_social_actions += 1;
                    }
                }
            }
            let enums: std::collections::BTreeSet<_> = diagnostics
                .unknown_enums
                .iter()
                .map(|field| {
                    format!(
                        "{}:{}={}",
                        field
                            .path
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join("."),
                        field.enum_type,
                        field.number
                    )
                })
                .collect();
            for key in enums {
                if method.unknown_enums.contains_key(&key) || method.unknown_enums.len() < 1024 {
                    *method.unknown_enums.entry(key).or_default() += 1;
                } else {
                    method.untracked_enums += 1;
                }
            }
            for field in diagnostics.absent_fields {
                *method.absent_fields.entry(field.into()).or_default() += 1;
            }
            // One occurrence per event avoids repeated wire fields skewing prevalence.
            let fields: std::collections::BTreeSet<_> = diagnostics
                .unknown_fields
                .iter()
                .map(|field| {
                    format!(
                        "{}:wire{}",
                        field
                            .path
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join("."),
                        field.wire_type
                    )
                })
                .collect();
            for field in fields {
                if !method.unknown_fields.contains_key(&field)
                    && method.unknown_fields.len() >= 1024
                {
                    method.untracked_fields += 1;
                } else {
                    *method.unknown_fields.entry(field).or_default() += 1;
                }
            }
        }
    }
}

impl DecodedEvent {
    /// Count the pinned emote field on the original wire, independently of normalization
    /// and diagnostic depth. `complete` refers to top-level wire inspection, not semantics.
    pub fn wire_emote_entries(&self) -> Option<(usize, bool)> {
        use ttl_sign_core::proto::{Reader, WireValue};
        let name = match self.method() {
            crate::method::CHAT => "emotes",
            crate::method::EMOTE_CHAT => "emote_list",
            _ => return None,
        };
        let target = self
            .schema
            .schema?
            .fields
            .iter()
            .find(|field| field.name == name)?
            .number;
        let payload_complete = self.normalization_status != NormalizationStatus::PayloadLimit;
        let mut reader = Reader::new(self.raw_payload());
        let mut entries = 0;
        for _ in 0..4096 {
            match reader.next_field() {
                None => return Some((entries, payload_complete)),
                Some(Ok((number, WireValue::Bytes(_)))) if number == target => entries += 1,
                Some(Ok(_)) => (),
                Some(Err(_)) => return Some((entries, false)),
            }
        }
        Some((entries, payload_complete && reader.next_field().is_none()))
    }

    pub fn diagnostics(&self) -> EventDiagnostics {
        fn visit(
            fields: &[SchemaField],
            path: &mut Vec<u32>,
            output: &mut Vec<UnknownField>,
            enums: &mut Vec<UnknownEnum>,
        ) {
            for field in fields {
                path.push(field.number);
                if field.descriptor.is_none() {
                    output.push(UnknownField {
                        path: path.clone(),
                        wire_type: field.wire_type,
                    });
                }
                if let SchemaValue::Message(object) = &field.value {
                    visit(&object.fields, path, output, enums);
                }
                if let SchemaValue::Enum {
                    number,
                    enum_type,
                    name: None,
                } = &field.value
                {
                    enums.push(UnknownEnum {
                        path: path.clone(),
                        enum_type,
                        number: *number,
                    });
                }
                path.pop();
            }
        }
        let mut unknown_fields = Vec::new();
        let mut unknown_enums = Vec::new();
        visit(
            &self.schema.fields,
            &mut Vec::new(),
            &mut unknown_fields,
            &mut unknown_enums,
        );
        let observed: &[&str] = match self.method() {
            crate::method::CHAT => &["user", "content"],
            crate::method::EMOTE_CHAT => &["user", "emote_list"],
            crate::method::GIFT => &["user", "gift_id", "gift", "repeat_count"],
            crate::method::LIKE => &["user", "count", "total"],
            crate::method::MEMBER => &["user"],
            crate::method::SOCIAL => &["user", "action"],
            _ => &[],
        };
        // A truncated schema cannot prove absence: report no speculative missing fields.
        let presence_complete = !self.schema.truncated && !self.schema.warning;
        let absent_fields = if presence_complete {
            observed
                .iter()
                .filter_map(|name| self.schema.field_named(name).is_none().then_some(*name))
                .collect()
        } else {
            Vec::new()
        };
        EventDiagnostics {
            normalization: self.normalization_status,
            schema_known: self.schema.is_known(),
            schema_truncated: self.schema.truncated,
            schema_warning: self.schema.warning,
            unknown_fields,
            unknown_enums,
            absent_fields,
            presence_complete,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_percent_is_none_when_total_is_zero() {
        let report = CoverageReport::default();
        assert_eq!(report.total, 0);
        assert_eq!(report.typed_percent(), None);
        assert_eq!(report.raw_wire_percent(), None);
        assert_eq!(report.unsupported_percent(), None);
        assert_eq!(report.unknown_percent(), None);
        assert_eq!(
            report.to_string(),
            "typed n/a (0/0), raw n/a (0/0), unsupported n/a (0/0), unknown n/a (0/0)"
        );
        let empty = CoverageReport::from_status_counts(&BTreeMap::new());
        assert_eq!(empty, report);
    }

    #[test]
    fn coverage_percent_partitions_mixed_statuses() {
        let mut counts = BTreeMap::new();
        counts.insert(NormalizationStatus::Normalized, 1159);
        counts.insert(NormalizationStatus::RawWire, 197);
        counts.insert(NormalizationStatus::UnsupportedMethod, 10);
        counts.insert(NormalizationStatus::MalformedWire, 3);
        counts.insert(NormalizationStatus::DecodeError, 2);
        counts.insert(NormalizationStatus::PayloadLimit, 1);
        let report = CoverageReport::from_status_counts(&counts);
        assert_eq!(report.typed, 1159);
        assert_eq!(report.raw_wire, 197);
        assert_eq!(report.unsupported, 10);
        assert_eq!(report.unknown, 6);
        assert_eq!(report.total, 1372);
        assert_eq!(
            report.typed + report.raw_wire + report.unsupported + report.unknown,
            report.total
        );
        let typed = report.typed_percent().unwrap();
        assert!((typed - 1159.0 * 100.0 / 1372.0).abs() < 1e-9);
        assert_eq!(
            report.to_string(),
            "typed 84.48% (1159/1372), raw 14.36% (197/1372), unsupported 0.73% (10/1372), unknown 0.44% (6/1372)"
        );
    }

    #[test]
    fn coverage_report_from_audit_report_uses_normalization_counts() {
        let mut audit = AuditReport::default();
        audit
            .normalization
            .insert(NormalizationStatus::Normalized, 4);
        audit.normalization.insert(NormalizationStatus::RawWire, 1);
        let report = CoverageReport::from_audit_report(&audit);
        assert_eq!(report.typed_percent(), Some(80.0));
        assert_eq!(report.raw_wire_percent(), Some(20.0));
        assert_eq!(report.unsupported_percent(), Some(0.0));
        assert_eq!(report.unknown_percent(), Some(0.0));
    }
}
