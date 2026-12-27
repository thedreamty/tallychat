use crate::config::FilterConfig;
use crate::model::{ChatMessage, DonationEvent};

/// Stateless filter rules applied before broadcasting incoming events.
pub struct MessageFilterEngine;

impl MessageFilterEngine {
    pub fn should_accept_message(msg: &ChatMessage, cfg: &FilterConfig) -> bool {
        if cfg.hidden_platforms.contains(&msg.platform) {
            return false;
        }

        let trimmed = msg.raw_text.trim();
        if cfg.hide_commands && trimmed.starts_with('!') && trimmed.len() > 1 {
            return false;
        }

        let login_lower = msg.author.login.to_lowercase();
        let display_lower = msg.author.display_name.to_lowercase();
        if cfg.ignored_users.iter().any(|user| {
            let u = user.trim().to_lowercase();
            !u.is_empty() && (u == login_lower || u == display_lower)
        }) {
            return false;
        }

        let text_lower = trimmed.to_lowercase();
        !cfg.muted_words.iter().any(|word| {
            let w = word.trim().to_lowercase();
            !w.is_empty() && text_lower.contains(&w)
        })
    }

    pub fn should_accept_donation(donation: &DonationEvent, cfg: &FilterConfig) -> bool {
        if !cfg.show_donations || cfg.hidden_platforms.contains(&donation.platform) {
            return false;
        }
        donation.amount >= cfg.min_donation_amount
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::model::{Author, AuthorRoles, MessageSegment, Platform};

    fn sample_msg(login: &str, text: &str) -> ChatMessage {
        ChatMessage {
            id: "1".into(),
            platform: Platform::Twitch,
            channel: "demo".into(),
            author: Author {
                display_name: login.into(),
                login: login.into(),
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
        }
    }

    #[test]
    fn hides_commands_when_enabled() {
        let cfg = FilterConfig {
            hide_commands: true,
            ..FilterConfig::default()
        };
        assert!(!MessageFilterEngine::should_accept_message(
            &sample_msg("viewer", "!uptime"),
            &cfg
        ));
        assert!(MessageFilterEngine::should_accept_message(
            &sample_msg("viewer", "hello!"),
            &cfg
        ));
    }

    #[test]
    fn filters_muted_word_case_insensitively() {
        let cfg = FilterConfig {
            muted_words: vec!["spamlink".into()],
            ..FilterConfig::default()
        };
        assert!(!MessageFilterEngine::should_accept_message(
            &sample_msg("viewer", "Check SPAMLINK right now"),
            &cfg
        ));
    }

    #[test]
    fn ignores_configured_bot_login() {
        let cfg = FilterConfig {
            ignored_users: vec!["Nightbot".into()],
            ..FilterConfig::default()
        };
        assert!(!MessageFilterEngine::should_accept_message(
            &sample_msg("nightbot", "Command output"),
            &cfg
        ));
    }

    #[test]
    fn filters_hidden_platform() {
        let cfg = FilterConfig {
            hidden_platforms: vec![Platform::Twitch],
            ..FilterConfig::default()
        };
        assert!(!MessageFilterEngine::should_accept_message(
            &sample_msg("viewer", "hi"),
            &cfg
        ));
    }
}
