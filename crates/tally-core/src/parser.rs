use std::collections::HashMap;

use crate::model::{AuthorRoles, EmoteProvider, HighlightKind, MessageSegment};

/// Metadata for a resolvable emote code (7TV, BTTV, FFZ, or native platform emote).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmoteEntry {
    pub code: String,
    pub url: String,
    pub provider: EmoteProvider,
    pub animated: bool,
}

/// Character-span native emote provided by platforms such as Twitch IRCv3 `emotes=`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeEmoteSpan {
    pub start_char: usize,
    pub end_char: usize,
    pub code: String,
    pub url: String,
    pub provider: EmoteProvider,
    pub animated: bool,
}

/// Lookup table mapping exact emote token strings to asset entries.
#[derive(Debug, Clone, Default)]
pub struct EmoteMap {
    entries: HashMap<String, EmoteEntry>,
}

impl EmoteMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, entry: EmoteEntry) {
        self.entries.insert(entry.code.clone(), entry);
    }

    pub fn merge(&mut self, other: EmoteMap) {
        self.entries.extend(other.entries);
    }

    pub fn get(&self, code: &str) -> Option<&EmoteEntry> {
        self.entries.get(code)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Splits raw chat text into structured segments and detects highlight triggers.
pub struct MessageParser;

impl MessageParser {
    pub fn parse(
        raw_text: &str,
        emotes: &EmoteMap,
        highlight_keywords: &[String],
        roles: &AuthorRoles,
    ) -> (Vec<MessageSegment>, Option<HighlightKind>) {
        Self::parse_with_native_emotes(raw_text, &[], emotes, highlight_keywords, roles)
    }

    /// Parses both character-span native emotes (e.g. Twitch IRCv3) and word-matched emotes (7TV/BTTV/FFZ).
    pub fn parse_with_native_emotes(
        raw_text: &str,
        native_spans: &[NativeEmoteSpan],
        emotes: &EmoteMap,
        highlight_keywords: &[String],
        roles: &AuthorRoles,
    ) -> (Vec<MessageSegment>, Option<HighlightKind>) {
        let mut segments: Vec<MessageSegment> = Vec::new();

        if native_spans.is_empty() {
            parse_text_tokens(raw_text, emotes, &mut segments);
        } else {
            let mut sorted: Vec<&NativeEmoteSpan> = native_spans.iter().collect();
            sorted.sort_by_key(|s| s.start_char);

            let chars: Vec<char> = raw_text.chars().collect();
            let mut cursor = 0usize;

            for span in sorted {
                if span.start_char < cursor || span.end_char >= chars.len() || span.start_char > span.end_char {
                    continue;
                }
                if span.start_char > cursor {
                    let slice: String = chars[cursor..span.start_char].iter().collect();
                    parse_text_tokens(&slice, emotes, &mut segments);
                }
                segments.push(MessageSegment::Emote {
                    code: span.code.clone(),
                    url: span.url.clone(),
                    provider: span.provider,
                    animated: span.animated,
                });
                cursor = span.end_char + 1;
            }

            if cursor < chars.len() {
                let tail: String = chars[cursor..].iter().collect();
                parse_text_tokens(&tail, emotes, &mut segments);
            }
        }

        let highlight = detect_highlight(raw_text, highlight_keywords, roles);
        (segments, highlight)
    }
}

fn parse_text_tokens(chunk: &str, emotes: &EmoteMap, segments: &mut Vec<MessageSegment>) {
    let mut text_buf = String::new();

    for (idx, token) in chunk.split(' ').enumerate() {
        if idx > 0 {
            text_buf.push(' ');
        }

        if let Some(entry) = emotes.get(token) {
            if !text_buf.is_empty() {
                segments.push(MessageSegment::Text {
                    value: std::mem::take(&mut text_buf),
                });
            }
            segments.push(MessageSegment::Emote {
                code: entry.code.clone(),
                url: entry.url.clone(),
                provider: entry.provider,
                animated: entry.animated,
            });
        } else if is_mention(token) {
            if !text_buf.is_empty() {
                segments.push(MessageSegment::Text {
                    value: std::mem::take(&mut text_buf),
                });
            }
            segments.push(MessageSegment::Mention {
                value: token.to_owned(),
            });
        } else if is_http_url(token) {
            if !text_buf.is_empty() {
                segments.push(MessageSegment::Text {
                    value: std::mem::take(&mut text_buf),
                });
            }
            segments.push(MessageSegment::Link {
                url: token.to_owned(),
                display: truncate_display_url(token, 48),
            });
        } else {
            text_buf.push_str(token);
        }
    }

    if !text_buf.is_empty() {
        segments.push(MessageSegment::Text { value: text_buf });
    }
}

fn is_mention(token: &str) -> bool {
    token.len() > 1 && token.starts_with('@') && !token.contains(' ')
}

fn is_http_url(token: &str) -> bool {
    token.starts_with("https://") || token.starts_with("http://")
}

fn truncate_display_url(url: &str, max_chars: usize) -> String {
    let stripped = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    if stripped.chars().count() <= max_chars {
        stripped.to_owned()
    } else {
        let mut out: String = stripped.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

fn detect_highlight(
    raw_text: &str,
    highlight_keywords: &[String],
    roles: &AuthorRoles,
) -> Option<HighlightKind> {
    let lower = raw_text.to_lowercase();
    if highlight_keywords.iter().any(|kw| {
        let trimmed = kw.trim();
        !trimmed.is_empty() && lower.contains(&trimmed.to_lowercase())
    }) {
        return Some(HighlightKind::Keyword);
    }
    if roles.broadcaster {
        return Some(HighlightKind::Broadcaster);
    }
    if roles.moderator {
        return Some(HighlightKind::Moderator);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_extracts_emote_mention_and_link() {
        let mut emotes = EmoteMap::new();
        emotes.insert(EmoteEntry {
            code: "KEKW".into(),
            url: "https://cdn.7tv.app/emote/test/1x.webp".into(),
            provider: EmoteProvider::SevenTv,
            animated: false,
        });

        let (segments, highlight) = MessageParser::parse(
            "Hello @streamer KEKW https://example.com/clip",
            &emotes,
            &["streamer".into()],
            &AuthorRoles::default(),
        );

        assert_eq!(highlight, Some(HighlightKind::Keyword));
        assert!(segments.iter().any(|s| matches!(s, MessageSegment::Emote { code, .. } if code == "KEKW")));
        assert!(segments.iter().any(|s| matches!(s, MessageSegment::Mention { value } if value == "@streamer")));
        assert!(segments.iter().any(|s| matches!(s, MessageSegment::Link { url, .. } if url == "https://example.com/clip")));
    }

    #[test]
    fn parse_combines_native_twitch_spans_with_third_party_emotes() {
        let mut emotes = EmoteMap::new();
        emotes.insert(EmoteEntry {
            code: "OMEGALUL".into(),
            url: "https://cdn.betterttv.net/emote/1/1x".into(),
            provider: EmoteProvider::Bttv,
            animated: false,
        });
        let spans = vec![NativeEmoteSpan {
            start_char: 0,
            end_char: 4,
            code: "Kappa".into(),
            url: "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0".into(),
            provider: EmoteProvider::Twitch,
            animated: false,
        }];
        let (segments, _) = MessageParser::parse_with_native_emotes(
            "Kappa привет OMEGALUL",
            &spans,
            &emotes,
            &[],
            &AuthorRoles::default(),
        );
        assert!(segments.iter().any(|s| matches!(s, MessageSegment::Emote { provider: EmoteProvider::Twitch, code, .. } if code == "Kappa")));
        assert!(segments.iter().any(|s| matches!(s, MessageSegment::Emote { provider: EmoteProvider::Bttv, code, .. } if code == "OMEGALUL")));
    }

    #[test]
    fn parse_highlights_moderator_without_keyword() {
        let roles = AuthorRoles {
            moderator: true,
            ..AuthorRoles::default()
        };
        let (_, highlight) = MessageParser::parse("Keep it civil", &EmoteMap::new(), &[], &roles);
        assert_eq!(highlight, Some(HighlightKind::Moderator));
    }
}
