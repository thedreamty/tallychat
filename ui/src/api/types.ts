export type Platform =
  | "twitch"
  | "you_tube"
  | "kick"
  | "vk_video"
  | "donation_alerts"
  | "simulator";

export type EventAudience = "public" | "streamer_only";

export type BadgeKind =
  | "broadcaster"
  | "moderator"
  | "vip"
  | "subscriber"
  | "founder"
  | "partner"
  | "custom";

export type ChannelEventKind =
  | "follow"
  | "subscribe"
  | "gift_sub"
  | "raid"
  | "cheer"
  | "announcement";

export type ModerationActionKind =
  | "message_deleted"
  | "user_timed_out"
  | "user_banned"
  | "room_state_changed";

export type ModerationCommandKind = "delete_message" | "timeout" | "ban";

export interface ChannelViewers {
  connector_id: string;
  platform: Platform;
  channel: string;
  label: string;
  count: number;
  is_live: boolean;
  is_test: boolean;
  updated_at: string;
}

export type OverlayTheme =
  | "broadcast-lower-third"
  | "compact-rail"
  | "clean-paper";

export type ChatLayoutMode = "inline" | "stacked";
export type ChatAnimation = "none" | "slide-up" | "slide-left" | "fade" | "pop";
export type UiTheme = "dark" | "light";
export type UiScale = "compact" | "comfortable" | "large";
export type ExportFormat = "txt" | "json";

export interface AuthorRoles {
  broadcaster: boolean;
  moderator: boolean;
  vip: boolean;
  subscriber: boolean;
}

export interface Badge {
  id: string;
  label: string;
  icon_url: string | null;
  kind?: BadgeKind;
}

export interface Author {
  display_name: string;
  login: string;
  color: string | null;
  badges: Badge[];
  roles: AuthorRoles;
}

export type MessageSegment =
  | { kind: "text"; value: string }
  | { kind: "emote"; code: string; url: string; provider: string; animated: boolean }
  | { kind: "mention"; value: string }
  | { kind: "link"; url: string; display: string };

export interface ChatMessage {
  id: string;
  platform: Platform;
  channel: string;
  author: Author;
  segments: MessageSegment[];
  raw_text: string;
  timestamp: string;
  reply_to: { parent_id: string; parent_author: string; preview: string } | null;
  highlight: string | null;
  hidden: boolean;
  is_test: boolean;
}

export interface DonationEvent {
  id: string;
  platform: Platform;
  sender: string;
  amount: number;
  currency: string;
  message: string;
  timestamp: string;
  is_test: boolean;
}

export interface ChannelEvent {
  id: string;
  platform: Platform;
  kind: ChannelEventKind;
  actor: string;
  target: string | null;
  count: number | null;
  message: string;
  audience: EventAudience;
  timestamp: string;
  is_test: boolean;
}

export interface ModerationEvent {
  id: string;
  platform: Platform;
  channel: string;
  kind: ModerationActionKind;
  target_user: string | null;
  moderator: string | null;
  duration_secs: number | null;
  reason: string;
  audience: EventAudience;
  timestamp: string;
  is_test: boolean;
}

export interface SystemNotice {
  id: string;
  platform: Platform | null;
  text: string;
  is_error: boolean;
  timestamp: string;
}

export type ConnectorState =
  | { state: "disconnected" }
  | { state: "connecting" }
  | { state: "connected" }
  | { state: "reconnecting"; attempt: number; next_retry_ms: number }
  | { state: "error"; message: string };

export interface ConnectorStatus {
  connector_id: string;
  platform: Platform;
  channel: string;
  state: ConnectorState;
  updated_at: string;
}

export type ChatEvent =
  | ({ type: "message" } & ChatMessage)
  | ({ type: "donation" } & DonationEvent)
  | ({ type: "channel_event" } & ChannelEvent)
  | ({ type: "moderation" } & ModerationEvent)
  | ({ type: "system_notice" } & SystemNotice)
  | ({ type: "connection_changed" } & ConnectorStatus)
  | { type: "message_deleted"; platform: Platform; message_id: string }
  | { type: "user_timed_out"; platform: Platform; username: string };

export interface ConnectorConfig {
  id: string;
  platform: Platform;
  label: string;
  channel: string;
  token: string | null;
  client_id?: string | null;
  enabled: boolean;
  simulator_interval_ms: number | null;
}

export interface FilterConfig {
  hide_commands: boolean;
  muted_words: string[];
  ignored_users: string[];
  hidden_platforms: Platform[];
  highlight_keywords: string[];
  min_donation_amount: number;
  show_donations: boolean;
  show_mod_actions_locally: boolean;
  show_channel_events_in_overlay: boolean;
}

export interface OverlayConfig {
  port: number;
  theme: OverlayTheme;
  font_size_px: number;
  max_messages: number;
  fade_after_secs: number;
  show_timestamps: boolean;
  show_platform_badges: boolean;
  custom_css: string;
  message_bg_color: string;
  message_bg_opacity: number;
  chat_bg_color: string;
  chat_bg_opacity: number;
  text_color: string;
  use_author_colors: boolean;
  message_radius_px: number;
  message_gap_px: number;
  message_padding_px: number;
  show_message_border: boolean;
  border_color: string;
  show_role_badges: boolean;
  layout_mode: ChatLayoutMode;
  message_animation: ChatAnimation;
  apply_to_desktop: boolean;
}

export interface AppConfig {
  channels: ConnectorConfig[];
  filters: FilterConfig;
  overlay: OverlayConfig;
  ui_theme: UiTheme;
  ui_scale: UiScale;
  always_on_top: boolean;
  compact_mode: boolean;
}

export interface EngineSnapshot {
  config: AppConfig;
  events: ChatEvent[];
  statuses: ConnectorStatus[];
  pinned_message: ChatMessage | null;
  overlay_clients: number;
  emote_count: number;
  persisted_history_count: number;
  viewers: ChannelViewers[];
  total_viewers: number;
  uptime_secs: number;
}

export type EngineEvent =
  | { kind: "snapshot"; data: EngineSnapshot }
  | { kind: "chat"; data: ChatEvent }
  | { kind: "config_updated"; data: AppConfig }
  | { kind: "pinned_changed"; data: { message: ChatMessage | null } }
  | { kind: "message_hidden"; data: { message_id: string } }
  | { kind: "user_muted"; data: { username: string } }
  | { kind: "history_cleared" }
  | { kind: "overlay_clients_changed"; data: { count: number } }
  | { kind: "emotes_loaded"; data: { count: number } }
  | { kind: "viewers_updated"; data: { total: number; channels: ChannelViewers[] } };

export const PLATFORM_LABELS: Record<Platform, string> = {
  twitch: "Twitch",
  you_tube: "YouTube",
  kick: "Kick",
  vk_video: "VK Video Live",
  donation_alerts: "DonationAlerts",
  simulator: "Симулятор",
};
