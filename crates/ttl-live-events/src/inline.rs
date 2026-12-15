//! Optional presentation of inline emotes using Studio 1.42.0 comment offsets.
use crate::{LiveEmote, MAX_EMOTES_PER_EVENT};

/// Borrowed segments for a renderer. Text and emotes remain separate so
/// untrusted message content never has to be interpolated into markup.
#[derive(Debug, PartialEq, Eq)]
pub enum ChatPart<'a> {
    Text(&'a str),
    Emote(&'a LiveEmote),
}

/// Studio counts Unicode scalar values in the combined text and emote stream.
/// Each earlier emote occupies one position. Keep wire order for ties, clamp
/// malformed offsets and ignore standalone emotes without an inline index.
/// Feed the complete inline list to preserve positions before filtering artwork.
pub fn splice_inline_emotes<'a>(text: &'a str, emotes: &'a [LiveEmote]) -> Vec<ChatPart<'a>> {
    let mut indexed: Vec<_> = emotes
        .iter()
        .take(MAX_EMOTES_PER_EVENT)
        .filter_map(|emote| Some((emote.index?, emote)))
        .collect();
    indexed.sort_by_key(|(index, _)| *index);
    let mut result = Vec::with_capacity(indexed.len() * 2 + 1);
    let mut chars = text.chars();
    let mut position = 0;
    for (previous, (index, emote)) in indexed.into_iter().enumerate() {
        let target = (index.max(0) as usize).saturating_sub(previous);
        let rest = chars.as_str();
        while position < target && chars.next().is_some() {
            position += 1;
        }
        let bytes = rest.len() - chars.as_str().len();
        if bytes != 0 {
            result.push(ChatPart::Text(&rest[..bytes]));
        }
        result.push(ChatPart::Emote(emote));
    }
    if !chars.as_str().is_empty() {
        result.push(ChatPart::Text(chars.as_str()));
    }
    result
}
