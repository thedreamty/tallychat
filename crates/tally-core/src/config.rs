use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::Platform;

fn default_port() -> u16 {
    48120
}
fn default_font_size_px() -> u16 {
    16
}
fn default_max_messages() -> usize {
    12
}
fn default_true() -> bool {
    true
}
fn default_message_bg_color() -> String {
    "#181A1E".into()
}
fn default_message_bg_opacity() -> u8 {
    86
}
fn default_chat_bg_color() -> String {
    "#111214".into()
}
fn default_text_color() -> String {
    "#F2F0EB".into()
}
fn default_message_radius_px() -> u8 {
    6
}
fn default_message_gap_px() -> u8 {
    6
}
fn default_message_padding_px() -> u8 {
    10
}
fn default_border_color() -> String {
    "#2C3038".into()
}

/// Configuration for a single platform connector instance.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorConfig {
    pub id: String,
    pub platform: Platform,
    pub label: String,
    pub channel: String,
    pub token: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    pub enabled: bool,
    pub simulator_interval_ms: Option<u64>,
}

impl fmt::Debug for ConnectorConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectorConfig")
            .field("id", &self.id)
            .field("platform", &self.platform)
            .field("label", &self.label)
            .field("channel", &self.channel)
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("client_id", &self.client_id)
            .field("enabled", &self.enabled)
            .field("simulator_interval_ms", &self.simulator_interval_ms)
            .finish()
    }
}

/// Rules applied to incoming chat messages, donations, and audience routing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilterConfig {
    #[serde(default)]
    pub hide_commands: bool,
    #[serde(default)]
    pub muted_words: Vec<String>,
    #[serde(default)]
    pub ignored_users: Vec<String>,
    #[serde(default)]
    pub hidden_platforms: Vec<Platform>,
    #[serde(default)]
    pub highlight_keywords: Vec<String>,
    #[serde(default)]
    pub min_donation_amount: f64,
    #[serde(default = "default_true")]
    pub show_donations: bool,
    #[serde(default = "default_true")]
    pub show_mod_actions_locally: bool,
    #[serde(default = "default_true")]
    pub show_channel_events_in_overlay: bool,
}

impl Default for FilterConfig {
    fn default() -> Self {
        Self {
            hide_commands: false,
            muted_words: Vec::new(),
            ignored_users: Vec::new(),
            hidden_platforms: Vec::new(),
            highlight_keywords: Vec::new(),
            min_donation_amount: 0.0,
            show_donations: true,
            show_mod_actions_locally: true,
            show_channel_events_in_overlay: true,
        }
    }
}

/// Visual layout themes supported by `/overlay/chat`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayTheme {
    #[default]
    BroadcastLowerThird,
    CompactRail,
    CleanPaper,
}

/// Message layout density for both the OBS overlay and desktop stream feed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatLayoutMode {
    #[default]
    Inline,
    Stacked,
}

/// Entrance animation preset for newly arriving chat messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChatAnimation {
    None,
    #[default]
    SlideUp,
    SlideLeft,
    Fade,
    Pop,
}

/// OBS Browser Source server and visual rendering settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayConfig {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub theme: OverlayTheme,
    #[serde(default = "default_font_size_px")]
    pub font_size_px: u16,
    #[serde(default = "default_max_messages")]
    pub max_messages: usize,
    #[serde(default)]
    pub fade_after_secs: u64,
    #[serde(default = "default_true")]
    pub show_timestamps: bool,
    #[serde(default = "default_true")]
    pub show_platform_badges: bool,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default = "default_message_bg_color")]
    pub message_bg_color: String,
    #[serde(default = "default_message_bg_opacity")]
    pub message_bg_opacity: u8,
    #[serde(default = "default_chat_bg_color")]
    pub chat_bg_color: String,
    #[serde(default)]
    pub chat_bg_opacity: u8,
    #[serde(default = "default_text_color")]
    pub text_color: String,
    #[serde(default = "default_true")]
    pub use_author_colors: bool,
    #[serde(default = "default_message_radius_px")]
    pub message_radius_px: u8,
    #[serde(default = "default_message_gap_px")]
    pub message_gap_px: u8,
    #[serde(default = "default_message_padding_px")]
    pub message_padding_px: u8,
    #[serde(default = "default_true")]
    pub show_message_border: bool,
    #[serde(default = "default_border_color")]
    pub border_color: String,
    #[serde(default = "default_true")]
    pub show_role_badges: bool,
    #[serde(default)]
    pub layout_mode: ChatLayoutMode,
    #[serde(default)]
    pub message_animation: ChatAnimation,
    #[serde(default = "default_true")]
    pub apply_to_desktop: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
            theme: OverlayTheme::BroadcastLowerThird,
            font_size_px: default_font_size_px(),
            max_messages: default_max_messages(),
            fade_after_secs: 0,
            show_timestamps: true,
            show_platform_badges: true,
            custom_css: String::new(),
            message_bg_color: default_message_bg_color(),
            message_bg_opacity: default_message_bg_opacity(),
            chat_bg_color: default_chat_bg_color(),
            chat_bg_opacity: 0,
            text_color: default_text_color(),
            use_author_colors: true,
            message_radius_px: default_message_radius_px(),
            message_gap_px: default_message_gap_px(),
            message_padding_px: default_message_padding_px(),
            show_message_border: true,
            border_color: default_border_color(),
            show_role_badges: true,
            layout_mode: ChatLayoutMode::Inline,
            message_animation: ChatAnimation::SlideUp,
            apply_to_desktop: true,
        }
    }
}

/// Desktop UI color scheme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiTheme {
    #[default]
    Dark,
    Light,
}

/// Overall desktop interface scale preset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiScale {
    Compact,
    #[default]
    Comfortable,
    Large,
}

/// Root persisted application configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub channels: Vec<ConnectorConfig>,
    #[serde(default)]
    pub filters: FilterConfig,
    #[serde(default)]
    pub overlay: OverlayConfig,
    #[serde(default)]
    pub ui_theme: UiTheme,
    #[serde(default)]
    pub ui_scale: UiScale,
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default)]
    pub compact_mode: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            channels: Vec::new(),
            filters: FilterConfig::default(),
            overlay: OverlayConfig::default(),
            ui_theme: UiTheme::Dark,
            ui_scale: UiScale::Comfortable,
            always_on_top: false,
            compact_mode: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connector_config_debug_redacts_token() {
        let cfg = ConnectorConfig {
            id: "tw-1".into(),
            platform: Platform::Twitch,
            label: "Main".into(),
            channel: "example".into(),
            token: Some("super_secret_oauth".into()),
            client_id: Some("cid-123".into()),
            enabled: true,
            simulator_interval_ms: None,
        };
        let debug = format!("{cfg:?}");
        assert!(!debug.contains("super_secret_oauth"));
        assert!(debug.contains("[REDACTED]"));
        assert!(debug.contains("cid-123"));
    }

    #[test]
    fn app_config_round_trips_json() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).expect("serialize");
        let back: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, cfg);
    }

    #[test]
    fn legacy_overlay_and_filter_config_deserialize_with_defaults() {
        let legacy = r#"{
            "channels": [],
            "filters": { "hide_commands": true },
            "overlay": {
                "port": 48120,
                "theme": "compact-rail",
                "font_size_px": 16,
                "max_messages": 10,
                "fade_after_secs": 0,
                "show_timestamps": false,
                "show_platform_badges": true,
                "custom_css": ""
            },
            "ui_theme": "dark",
            "always_on_top": false
        }"#;
        let parsed: AppConfig = serde_json::from_str(legacy).expect("deserialize legacy");
        assert!(parsed.filters.hide_commands);
        assert!(parsed.filters.show_donations);
        assert!(parsed.filters.show_mod_actions_locally);
        assert!(parsed.filters.show_channel_events_in_overlay);
        assert!(!parsed.compact_mode);
        assert_eq!(parsed.overlay.theme, OverlayTheme::CompactRail);
        assert_eq!(parsed.overlay.message_bg_color, "#181A1E");
        assert_eq!(parsed.overlay.message_animation, ChatAnimation::SlideUp);
    }
}
