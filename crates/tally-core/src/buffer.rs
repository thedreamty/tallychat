use std::collections::VecDeque;

use crate::model::{ChatEvent, ChatMessage, ExportFormat, Platform};

/// Bounded ring buffer retaining recent chat events for replay and export.
#[derive(Debug, Clone)]
pub struct EventRingBuffer {
    capacity: usize,
    events: VecDeque<ChatEvent>,
}

impl EventRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            events: VecDeque::new(),
        }
    }

    pub fn push(&mut self, event: ChatEvent) {
        if self.events.len() >= self.capacity {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    pub fn snapshot(&self) -> Vec<ChatEvent> {
        self.events.iter().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn find_message(&self, message_id: &str) -> Option<ChatMessage> {
        self.events.iter().rev().find_map(|ev| match ev {
            ChatEvent::Message(msg) if msg.id == message_id => Some((**msg).clone()),
            _ => None,
        })
    }

    pub fn mark_deleted(&mut self, platform: Option<Platform>, message_id: &str) -> bool {
        let mut updated = false;
        for ev in &mut self.events {
            if let ChatEvent::Message(msg) = ev
                && msg.id == message_id
                && platform.is_none_or(|p| msg.platform == p)
            {
                msg.hidden = true;
                updated = true;
            }
        }
        updated
    }

    pub fn hide_by_user(&mut self, platform: Option<Platform>, username: &str) -> usize {
        let target = username.to_lowercase();
        let mut count = 0;
        for ev in &mut self.events {
            if let ChatEvent::Message(msg) = ev
                && platform.is_none_or(|p| msg.platform == p)
                && (msg.author.login.to_lowercase() == target
                    || msg.author.display_name.to_lowercase() == target)
                && !msg.hidden
            {
                msg.hidden = true;
                count += 1;
            }
        }
        count
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn export(&self, format: ExportFormat) -> String {
        match format {
            ExportFormat::Json => {
                serde_json::to_string_pretty(&self.snapshot()).unwrap_or_else(|_| "[]".into())
            }
            ExportFormat::Txt => {
                let mut out = String::new();
                for ev in &self.events {
                    match ev {
                        ChatEvent::Message(msg) if !msg.hidden => {
                            out.push_str(&format!(
                                "[{}] [{}] {}: {}\n",
                                msg.timestamp.format("%Y-%m-%d %H:%M:%S"),
                                msg.platform.short_code(),
                                msg.author.display_name,
                                msg.raw_text
                            ));
                        }
                        ChatEvent::Donation(don) => {
                            out.push_str(&format!(
                                "[{}] [{}] DONATION {} {:.2} {}: {}\n",
                                don.timestamp.format("%Y-%m-%d %H:%M:%S"),
                                don.platform.short_code(),
                                don.sender,
                                don.amount,
                                don.currency,
                                don.message
                            ));
                        }
                        ChatEvent::ChannelEvent(ch_ev) => {
                            out.push_str(&format!(
                                "[{}] [{}] EVENT {:?} {}: {}\n",
                                ch_ev.timestamp.format("%Y-%m-%d %H:%M:%S"),
                                ch_ev.platform.short_code(),
                                ch_ev.kind,
                                ch_ev.actor,
                                ch_ev.message
                            ));
                        }
                        ChatEvent::Moderation(mod_ev) => {
                            out.push_str(&format!(
                                "[{}] [{}] [MOD] {:?} {}\n",
                                mod_ev.timestamp.format("%Y-%m-%d %H:%M:%S"),
                                mod_ev.platform.short_code(),
                                mod_ev.kind,
                                mod_ev.reason
                            ));
                        }
                        ChatEvent::SystemNotice(notice) => {
                            out.push_str(&format!(
                                "[{}] [SYS] {}\n",
                                notice.timestamp.format("%Y-%m-%d %H:%M:%S"),
                                notice.text
                            ));
                        }
                        _ => {}
                    }
                }
                out
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::model::{Author, AuthorRoles, MessageSegment};

    fn msg_event(id: &str, user: &str, text: &str) -> ChatEvent {
        ChatEvent::Message(Box::new(ChatMessage {
            id: id.into(),
            platform: Platform::Twitch,
            channel: "demo".into(),
            author: Author {
                display_name: user.into(),
                login: user.to_lowercase(),
                color: None,
                badges: Vec::new(),
                roles: AuthorRoles::default(),
            },
            segments: vec![MessageSegment::Text {
                value: text.into(),
            }],
            raw_text: text.into(),
            timestamp: Utc::now(),
            reply_to: None,
            highlight: None,
            hidden: false,
            is_test: false,
        }))
    }

    #[test]
    fn ring_buffer_evicts_oldest_when_full() {
        let mut buf = EventRingBuffer::new(2);
        buf.push(msg_event("1", "a", "one"));
        buf.push(msg_event("2", "b", "two"));
        buf.push(msg_event("3", "c", "three"));

        assert_eq!(buf.len(), 2);
        assert!(buf.find_message("1").is_none());
        assert!(buf.find_message("3").is_some());
    }

    #[test]
    fn export_txt_skips_hidden_messages() {
        let mut buf = EventRingBuffer::new(10);
        buf.push(msg_event("1", "alice", "visible line"));
        buf.push(msg_event("2", "bob", "removed line"));
        buf.mark_deleted(Some(Platform::Twitch), "2");

        let txt = buf.export(ExportFormat::Txt);
        assert!(txt.contains("visible line"));
        assert!(!txt.contains("removed line"));
    }
}
