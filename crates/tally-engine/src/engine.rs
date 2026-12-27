use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tally_connectors::build_connector;
use tally_connectors::emotes::load_global_emotes;
use tally_connectors::twitch::TwitchConnector;
use tally_connectors::twitch_api::TwitchHelixClient;
use tally_connectors::twitch_eventsub::TwitchEventSubConnector;
use tally_core::{
    AppConfig, Author, AuthorRoles, Badge, BadgeKind, ChannelViewers, ChatConnector, ChatEvent,
    ChatMessage, ConnectorConfig, ConnectorError, ConnectorState, ConnectorStatus, EmoteMap,
    EventAudience, EventRingBuffer, ExportFormat, FilterConfig, MessageFilterEngine, MessageParser,
    ModerationActionKind, ModerationCommandKind, ModerationEvent, OverlayConfig, Platform,
    SystemNotice, UiScale, UiTheme,
};
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, Mutex, RwLock};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

use crate::history::{HistoryError, HistoryStore};
use crate::storage::{load_config, save_config, StorageError};

const DEFAULT_BUFFER_CAPACITY: usize = 1000;
const HYDRATE_HISTORY_LIMIT: usize = 500;
const BROADCAST_CAPACITY: usize = 512;

/// Errors returned by engine operations.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("history database error: {0}")]
    History(#[from] HistoryError),
    #[error("channel '{0}' not found")]
    ChannelNotFound(String),
    #[error("message '{0}' not found")]
    MessageNotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("{0}")]
    ActionFailed(String),
}

/// Event pushed over WebSocket and Tauri IPC to connected UIs and OBS overlays.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum EngineEvent {
    Chat(ChatEvent),
    ConfigUpdated(AppConfig),
    PinnedChanged { message: Option<ChatMessage> },
    MessageHidden { message_id: String },
    UserMuted { username: String },
    HistoryCleared,
    OverlayClientsChanged { count: usize },
    EmotesLoaded { count: usize },
    ViewersUpdated { total: u64, channels: Vec<ChannelViewers> },
}

/// Point-in-time state snapshot sent to new UI and OBS overlay clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSnapshot {
    pub config: AppConfig,
    pub events: Vec<ChatEvent>,
    pub statuses: Vec<ConnectorStatus>,
    pub pinned_message: Option<ChatMessage>,
    pub overlay_clients: usize,
    pub emote_count: usize,
    pub persisted_history_count: usize,
    pub viewers: Vec<ChannelViewers>,
    pub total_viewers: u64,
    pub uptime_secs: u64,
}

struct EngineInner {
    config_path: PathBuf,
    started_at: Instant,
    config: RwLock<AppConfig>,
    buffer: RwLock<EventRingBuffer>,
    history: HistoryStore,
    statuses: RwLock<HashMap<String, ConnectorStatus>>,
    viewers: RwLock<HashMap<String, ChannelViewers>>,
    outbound_txs: Mutex<HashMap<String, mpsc::Sender<String>>>,
    pinned: RwLock<Option<ChatMessage>>,
    active_tokens: Mutex<HashMap<String, CancellationToken>>,
    emotes: Arc<RwLock<EmoteMap>>,
    overlay_clients: AtomicUsize,
    event_tx: mpsc::Sender<ChatEvent>,
    broadcast_tx: broadcast::Sender<EngineEvent>,
}

/// Cloneable handle to the TallyChat runtime supervisor.
#[derive(Clone)]
pub struct AppEngine {
    inner: Arc<EngineInner>,
}

impl AppEngine {
    /// Initializes the engine, loads persisted config and SQLite history, and starts the event loop.
    pub fn new(config_path: PathBuf) -> Result<Self, EngineError> {
        let config = load_config(&config_path)?;
        let history_path = HistoryStore::default_path_for_config(&config_path);
        let history = HistoryStore::open(&history_path)?;

        let mut buffer = EventRingBuffer::new(DEFAULT_BUFFER_CAPACITY);
        for ev in history.load_recent_sync(HYDRATE_HISTORY_LIMIT) {
            buffer.push(ev);
        }

        let mut statuses = HashMap::new();
        for ch in &config.channels {
            statuses.insert(
                ch.id.clone(),
                ConnectorStatus {
                    connector_id: ch.id.clone(),
                    platform: ch.platform,
                    channel: ch.channel.clone(),
                    state: ConnectorState::Disconnected,
                    updated_at: Utc::now(),
                },
            );
        }

        let (event_tx, event_rx) = mpsc::channel::<ChatEvent>(512);
        let (broadcast_tx, _) = broadcast::channel::<EngineEvent>(BROADCAST_CAPACITY);

        let engine = Self {
            inner: Arc::new(EngineInner {
                config_path,
                started_at: Instant::now(),
                config: RwLock::new(config),
                buffer: RwLock::new(buffer),
                history,
                statuses: RwLock::new(statuses),
                viewers: RwLock::new(HashMap::new()),
                outbound_txs: Mutex::new(HashMap::new()),
                pinned: RwLock::new(None),
                active_tokens: Mutex::new(HashMap::new()),
                emotes: Arc::new(RwLock::new(EmoteMap::new())),
                overlay_clients: AtomicUsize::new(0),
                event_tx,
                broadcast_tx,
            }),
        };

        let dispatcher = engine.clone();
        tokio::spawn(async move {
            dispatcher.run_event_loop(event_rx).await;
        });

        Ok(engine)
    }

    /// Loads global 7TV, BTTV, and FFZ emotes concurrently without blocking startup.
    pub fn spawn_emote_preload(&self) {
        let emotes = Arc::clone(&self.inner.emotes);
        let tx = self.inner.broadcast_tx.clone();
        tokio::spawn(async move {
            let count = load_global_emotes(emotes).await;
            if count > 0 {
                let _ = tx.send(EngineEvent::EmotesLoaded { count });
            }
        });
    }

    async fn run_event_loop(self, mut rx: mpsc::Receiver<ChatEvent>) {
        while let Some(event) = rx.recv().await {
            match &event {
                ChatEvent::Message(msg) => {
                    let filters = self.inner.config.read().await.filters.clone();
                    if !MessageFilterEngine::should_accept_message(msg, &filters) {
                        continue;
                    }
                    self.inner.buffer.write().await.push(event.clone());
                    self.inner.history.insert(event.clone()).await;
                }
                ChatEvent::Donation(don) => {
                    let filters = self.inner.config.read().await.filters.clone();
                    if !MessageFilterEngine::should_accept_donation(don, &filters) {
                        continue;
                    }
                    self.inner.buffer.write().await.push(event.clone());
                    self.inner.history.insert(event.clone()).await;
                }
                ChatEvent::ChannelEvent(_) | ChatEvent::Moderation(_) | ChatEvent::SystemNotice(_) => {
                    self.inner.buffer.write().await.push(event.clone());
                    self.inner.history.insert(event.clone()).await;
                }
                ChatEvent::ConnectionChanged(status) => {
                    self.inner
                        .statuses
                        .write()
                        .await
                        .insert(status.connector_id.clone(), status.clone());
                    if matches!(
                        status.state,
                        ConnectorState::Disconnected | ConnectorState::Error { .. }
                    ) {
                        let removed = self
                            .inner
                            .viewers
                            .write()
                            .await
                            .remove(&status.connector_id)
                            .is_some();
                        if removed {
                            self.broadcast_viewers().await;
                        }
                    }
                }
                ChatEvent::ViewerCountUpdated {
                    connector_id,
                    platform,
                    channel,
                    count,
                    is_live,
                    is_test,
                } => {
                    let label = self
                        .inner
                        .config
                        .read()
                        .await
                        .channels
                        .iter()
                        .find(|c| c.id == *connector_id)
                        .map(|c| c.label.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| channel.clone());
                    self.inner.viewers.write().await.insert(
                        connector_id.clone(),
                        ChannelViewers {
                            connector_id: connector_id.clone(),
                            platform: *platform,
                            channel: channel.clone(),
                            label,
                            count: *count,
                            is_live: *is_live,
                            is_test: *is_test,
                            updated_at: Utc::now(),
                        },
                    );
                    self.broadcast_viewers().await;
                    continue;
                }
                ChatEvent::MessageDeleted {
                    platform,
                    message_id,
                } => {
                    self.inner
                        .buffer
                        .write()
                        .await
                        .mark_deleted(Some(*platform), message_id);
                    self.inner.history.mark_deleted(message_id.clone()).await;
                }
                ChatEvent::UserTimedOut { platform, username } => {
                    self.inner
                        .buffer
                        .write()
                        .await
                        .hide_by_user(Some(*platform), username);
                    self.inner.history.hide_by_user(username.clone()).await;
                }
            }
            let _ = self.inner.broadcast_tx.send(EngineEvent::Chat(event));
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.broadcast_tx.subscribe()
    }

    pub fn register_overlay_client(&self) -> usize {
        let count = self.inner.overlay_clients.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::OverlayClientsChanged { count });
        count
    }

    pub fn unregister_overlay_client(&self) -> usize {
        let mut current = self.inner.overlay_clients.load(Ordering::SeqCst);
        let count = loop {
            let next = current.saturating_sub(1);
            match self.inner.overlay_clients.compare_exchange(
                current,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break next,
                Err(actual) => current = actual,
            }
        };
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::OverlayClientsChanged { count });
        count
    }

    async fn viewers_snapshot(&self) -> (u64, Vec<ChannelViewers>) {
        let mut list: Vec<ChannelViewers> = self
            .inner
            .viewers
            .read()
            .await
            .values()
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            a.platform
                .label()
                .cmp(b.platform.label())
                .then_with(|| a.label.cmp(&b.label))
                .then_with(|| a.channel.cmp(&b.channel))
        });
        let total = list
            .iter()
            .filter(|v| v.is_live)
            .map(|v| v.count)
            .sum();
        (total, list)
    }

    async fn broadcast_viewers(&self) {
        let (total, channels) = self.viewers_snapshot().await;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::ViewersUpdated { total, channels });
    }

    pub async fn snapshot(&self) -> EngineSnapshot {
        let config = self.inner.config.read().await.clone();
        let events = self.inner.buffer.read().await.snapshot();
        let statuses: Vec<ConnectorStatus> = self
            .inner
            .statuses
            .read()
            .await
            .values()
            .cloned()
            .collect();
        let pinned_message = self.inner.pinned.read().await.clone();
        let emote_count = self.inner.emotes.read().await.len();
        let persisted_history_count = self.inner.history.count().await;
        let (total_viewers, viewers) = self.viewers_snapshot().await;
        EngineSnapshot {
            config,
            events,
            statuses,
            pinned_message,
            overlay_clients: self.inner.overlay_clients.load(Ordering::SeqCst),
            emote_count,
            persisted_history_count,
            viewers,
            total_viewers,
            uptime_secs: self.inner.started_at.elapsed().as_secs(),
        }
    }

    async fn persist_config(&self, cfg: &AppConfig) -> Result<(), EngineError> {
        save_config(&self.inner.config_path, cfg)?;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::ConfigUpdated(cfg.clone()));
        Ok(())
    }

    pub async fn start_enabled_connectors(&self) {
        let enabled_ids: Vec<String> = self
            .inner
            .config
            .read()
            .await
            .channels
            .iter()
            .filter(|ch| ch.enabled)
            .map(|ch| ch.id.clone())
            .collect();
        for id in enabled_ids {
            if let Err(err) = self.connect_channel(&id).await {
                warn!("failed to start enabled channel {id}: {err}");
            }
        }
    }

    pub async fn add_channel(
        &self,
        mut channel: ConnectorConfig,
    ) -> Result<ConnectorConfig, EngineError> {
        if channel.channel.trim().is_empty() && channel.platform != Platform::DonationAlerts {
            return Err(EngineError::InvalidInput("channel name is required".into()));
        }
        if channel.id.trim().is_empty() {
            channel.id = format!(
                "{}-{}",
                channel.platform.short_code().to_lowercase(),
                Uuid::new_v4().simple()
            );
        }
        if channel.label.trim().is_empty() {
            channel.label = if channel.channel.trim().is_empty() {
                channel.platform.label().to_owned()
            } else {
                format!("{} / {}", channel.platform.label(), channel.channel.trim())
            };
        }

        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            cfg.channels.push(channel.clone());
            cfg.clone()
        };
        self.inner.statuses.write().await.insert(
            channel.id.clone(),
            ConnectorStatus {
                connector_id: channel.id.clone(),
                platform: channel.platform,
                channel: channel.channel.clone(),
                state: ConnectorState::Disconnected,
                updated_at: Utc::now(),
            },
        );
        self.persist_config(&cfg_snapshot).await?;

        if channel.enabled {
            self.connect_channel(&channel.id).await?;
        }
        Ok(channel)
    }

    pub async fn update_channel(&self, updated: ConnectorConfig) -> Result<(), EngineError> {
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            let slot = cfg
                .channels
                .iter_mut()
                .find(|ch| ch.id == updated.id)
                .ok_or_else(|| EngineError::ChannelNotFound(updated.id.clone()))?;
            *slot = updated.clone();
            cfg.clone()
        };
        self.persist_config(&cfg_snapshot).await?;

        self.disconnect_channel(&updated.id).await;
        if updated.enabled {
            self.connect_channel(&updated.id).await?;
        }
        Ok(())
    }

    pub async fn remove_channel(&self, id: &str) -> Result<(), EngineError> {
        self.disconnect_channel(id).await;
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            let before = cfg.channels.len();
            cfg.channels.retain(|ch| ch.id != id);
            if cfg.channels.len() == before {
                return Err(EngineError::ChannelNotFound(id.to_owned()));
            }
            cfg.clone()
        };
        self.inner.statuses.write().await.remove(id);
        self.inner.outbound_txs.lock().await.remove(id);
        if self.inner.viewers.write().await.remove(id).is_some() {
            self.broadcast_viewers().await;
        }
        self.persist_config(&cfg_snapshot).await?;
        Ok(())
    }

    pub async fn connect_channel(&self, id: &str) -> Result<(), EngineError> {
        let channel_cfg = self
            .inner
            .config
            .read()
            .await
            .channels
            .iter()
            .find(|ch| ch.id == id)
            .cloned()
            .ok_or_else(|| EngineError::ChannelNotFound(id.to_owned()))?;

        if let Some(prev) = self.inner.active_tokens.lock().await.remove(id) {
            prev.cancel();
        }

        let cancel = CancellationToken::new();
        self.inner
            .active_tokens
            .lock()
            .await
            .insert(id.to_owned(), cancel.clone());

        // Start Twitch EventSub companion when both OAuth token and Client ID are provided.
        if channel_cfg.platform == Platform::Twitch
            && channel_cfg
                .token
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty())
            && channel_cfg
                .client_id
                .as_deref()
                .is_some_and(|c| !c.trim().is_empty())
        {
            let es = TwitchEventSubConnector::new(channel_cfg.clone());
            let es_tx = self.inner.event_tx.clone();
            let es_cancel = cancel.clone();
            tokio::spawn(async move {
                if let Err(err) = es.run(es_tx, es_cancel).await {
                    warn!("Twitch EventSub stopped: {err}");
                }
            });
        }

        let connector: Box<dyn ChatConnector> = if channel_cfg.platform == Platform::Twitch {
            let (out_tx, out_rx) = mpsc::channel::<String>(32);
            self.inner
                .outbound_txs
                .lock()
                .await
                .insert(id.to_owned(), out_tx);
            Box::new(TwitchConnector::new_with_outbound(
                channel_cfg.clone(),
                Arc::clone(&self.inner.emotes),
                out_rx,
            ))
        } else {
            self.inner.outbound_txs.lock().await.remove(id);
            build_connector(channel_cfg.clone(), Arc::clone(&self.inner.emotes))
        };
        let tx = self.inner.event_tx.clone();
        let active_tokens = self.inner.clone();
        let id_owned = id.to_owned();

        tokio::spawn(async move {
            info!("starting connector {id_owned}");
            if let Err(err) = connector.run(tx.clone(), cancel).await {
                let _ = tx
                    .send(ChatEvent::SystemNotice(SystemNotice {
                        id: format!("sys-{}", Uuid::new_v4()),
                        platform: Some(channel_cfg.platform),
                        text: err.to_string(),
                        is_error: true,
                        timestamp: Utc::now(),
                    }))
                    .await;
            }
            active_tokens.active_tokens.lock().await.remove(&id_owned);
            active_tokens.outbound_txs.lock().await.remove(&id_owned);
        });

        Ok(())
    }

    pub async fn disconnect_channel(&self, id: &str) {
        if let Some(token) = self.inner.active_tokens.lock().await.remove(id) {
            token.cancel();
        }
        self.inner.outbound_txs.lock().await.remove(id);
        if self.inner.viewers.write().await.remove(id).is_some() {
            self.broadcast_viewers().await;
        }
        let maybe_meta = self
            .inner
            .config
            .read()
            .await
            .channels
            .iter()
            .find(|ch| ch.id == id)
            .map(|ch| (ch.platform, ch.channel.clone()));
        if let Some((platform, channel)) = maybe_meta {
            let status = ConnectorStatus {
                connector_id: id.to_owned(),
                platform,
                channel,
                state: ConnectorState::Disconnected,
                updated_at: Utc::now(),
            };
            self.inner
                .statuses
                .write()
                .await
                .insert(id.to_owned(), status.clone());
            let _ = self
                .inner
                .broadcast_tx
                .send(EngineEvent::Chat(ChatEvent::ConnectionChanged(status)));
        }
    }

    pub async fn update_filters(&self, filters: FilterConfig) -> Result<(), EngineError> {
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            cfg.filters = filters;
            cfg.clone()
        };
        self.persist_config(&cfg_snapshot).await
    }

    pub async fn update_overlay(&self, mut overlay: OverlayConfig) -> Result<(), EngineError> {
        overlay.font_size_px = overlay.font_size_px.clamp(11, 32);
        overlay.max_messages = overlay.max_messages.clamp(3, 50);
        overlay.message_bg_opacity = overlay.message_bg_opacity.min(100);
        overlay.chat_bg_opacity = overlay.chat_bg_opacity.min(100);
        overlay.message_radius_px = overlay.message_radius_px.min(20);
        overlay.message_gap_px = overlay.message_gap_px.clamp(2, 20);
        overlay.message_padding_px = overlay.message_padding_px.clamp(4, 18);
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            overlay.port = cfg.overlay.port;
            cfg.overlay = overlay;
            cfg.clone()
        };
        self.persist_config(&cfg_snapshot).await
    }

    pub async fn set_preferences(
        &self,
        ui_theme: UiTheme,
        always_on_top: bool,
        compact_mode: bool,
        ui_scale: UiScale,
    ) -> Result<(), EngineError> {
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            cfg.ui_theme = ui_theme;
            cfg.always_on_top = always_on_top;
            cfg.compact_mode = compact_mode;
            cfg.ui_scale = ui_scale;
            cfg.clone()
        };
        self.persist_config(&cfg_snapshot).await
    }

    pub async fn pin_message(&self, message_id: &str) -> Result<ChatMessage, EngineError> {
        let msg = self
            .inner
            .buffer
            .read()
            .await
            .find_message(message_id)
            .ok_or_else(|| EngineError::MessageNotFound(message_id.to_owned()))?;
        *self.inner.pinned.write().await = Some(msg.clone());
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::PinnedChanged {
                message: Some(msg.clone()),
            });
        Ok(msg)
    }

    pub async fn unpin_message(&self) {
        *self.inner.pinned.write().await = None;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::PinnedChanged { message: None });
    }

    pub async fn hide_message(&self, message_id: &str) {
        self.inner
            .buffer
            .write()
            .await
            .mark_deleted(None, message_id);
        self.inner.history.mark_deleted(message_id.to_owned()).await;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::MessageHidden {
                message_id: message_id.to_owned(),
            });
    }

    pub async fn mute_author(&self, username: &str) -> Result<(), EngineError> {
        let trimmed = username.trim();
        if trimmed.is_empty() {
            return Err(EngineError::InvalidInput("username is empty".into()));
        }
        self.inner.buffer.write().await.hide_by_user(None, trimmed);
        self.inner.history.hide_by_user(trimmed.to_owned()).await;
        let cfg_snapshot = {
            let mut cfg = self.inner.config.write().await;
            if !cfg
                .filters
                .ignored_users
                .iter()
                .any(|u| u.eq_ignore_ascii_case(trimmed))
            {
                cfg.filters.ignored_users.push(trimmed.to_owned());
            }
            cfg.clone()
        };
        self.persist_config(&cfg_snapshot).await?;
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::UserMuted {
                username: trimmed.to_owned(),
            });
        Ok(())
    }

    pub async fn clear_history(&self) {
        self.inner.buffer.write().await.clear();
        self.inner.history.clear().await;
        *self.inner.pinned.write().await = None;
        let _ = self.inner.broadcast_tx.send(EngineEvent::HistoryCleared);
        let _ = self
            .inner
            .broadcast_tx
            .send(EngineEvent::PinnedChanged { message: None });
    }

    pub async fn send_test_message(
        &self,
        platform: Platform,
        author: String,
        text: String,
    ) -> Result<(), EngineError> {
        let body = text.trim();
        if body.is_empty() {
            return Err(EngineError::InvalidInput("message text is empty".into()));
        }
        let author_name = if author.trim().is_empty() {
            "test_viewer".to_owned()
        } else {
            author.trim().to_owned()
        };
        let roles = AuthorRoles::default();
        let emotes = self.inner.emotes.read().await;
        let highlight_keywords = self
            .inner
            .config
            .read()
            .await
            .filters
            .highlight_keywords
            .clone();
        let (segments, parsed_hl) =
            MessageParser::parse(body, &emotes, &highlight_keywords, &roles);
        drop(emotes);

        let ev = ChatEvent::Message(Box::new(ChatMessage {
            id: format!("test-{}", Uuid::new_v4()),
            platform,
            channel: "preview".into(),
            author: Author {
                display_name: author_name.clone(),
                login: author_name.to_lowercase(),
                color: Some("#E0912B".into()),
                badges: Vec::new(),
                roles,
            },
            segments,
            raw_text: body.to_owned(),
            timestamp: Utc::now(),
            reply_to: None,
            highlight: parsed_hl,
            hidden: false,
            is_test: true,
        }));
        self.inner
            .event_tx
            .send(ev)
            .await
            .map_err(|_| EngineError::InvalidInput("engine event loop stopped".into()))
    }

    pub async fn send_chat_message(
        &self,
        channel_id: &str,
        text: String,
    ) -> Result<(), EngineError> {
        let body = text.trim();
        if body.is_empty() {
            return Err(EngineError::InvalidInput("Введите текст сообщения.".into()));
        }
        if body.chars().count() > 500 {
            return Err(EngineError::InvalidInput(
                "Сообщение длиннее 500 символов.".into(),
            ));
        }

        let channel_cfg = self
            .inner
            .config
            .read()
            .await
            .channels
            .iter()
            .find(|ch| ch.id == channel_id)
            .cloned()
            .ok_or_else(|| EngineError::ChannelNotFound(channel_id.to_owned()))?;

        match channel_cfg.platform {
            Platform::Simulator => {
                self.emit_local_echo(
                    Platform::Simulator,
                    &channel_cfg.channel,
                    "Вы (симулятор)",
                    body,
                    true,
                )
                .await
            }
            Platform::Twitch => {
                let token = channel_cfg
                    .token
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        EngineError::InvalidInput(
                            "Для отправки сообщений на Twitch укажите OAuth-токен в настройках канала.".into(),
                        )
                    })?;

                let client_id = channel_cfg
                    .client_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                if let Some(cid) = client_id {
                    let helix = TwitchHelixClient::new()
                        .map_err(|e| EngineError::ActionFailed(e.to_string()))?;
                    match helix
                        .send_chat_message(&channel_cfg.channel, body, token, cid)
                        .await
                    {
                        Ok(()) => return Ok(()),
                        Err(ConnectorError::AuthFailed { reason, .. }) => {
                            let maybe_out = self
                                .inner
                                .outbound_txs
                                .lock()
                                .await
                                .get(&channel_cfg.id)
                                .cloned();
                            if let Some(out_tx) = maybe_out
                                && out_tx.send(body.to_owned()).await.is_ok()
                            {
                                return self
                                    .emit_local_echo(
                                        Platform::Twitch,
                                        &channel_cfg.channel,
                                        &channel_cfg.channel,
                                        body,
                                        false,
                                    )
                                    .await;
                            }
                            return Err(EngineError::ActionFailed(format!(
                                "Twitch отклонил отправку: {reason}"
                            )));
                        }
                        Err(err) => {
                            return Err(EngineError::ActionFailed(err.to_string()));
                        }
                    }
                }

                let out_tx = self
                    .inner
                    .outbound_txs
                    .lock()
                    .await
                    .get(&channel_cfg.id)
                    .cloned()
                    .ok_or_else(|| {
                        EngineError::ActionFailed(
                            "Канал Twitch не подключён. Подключите его перед отправкой.".into(),
                        )
                    })?;

                out_tx.send(body.to_owned()).await.map_err(|_| {
                    EngineError::ActionFailed("Соединение Twitch IRC закрыто.".into())
                })?;
                self.emit_local_echo(
                    Platform::Twitch,
                    &channel_cfg.channel,
                    &channel_cfg.channel,
                    body,
                    false,
                )
                .await
            }
            other => Err(EngineError::InvalidInput(format!(
                "Отправка сообщений пока поддерживается только для Twitch и Симулятора (выбрано: {}).",
                other.label()
            ))),
        }
    }

    async fn emit_local_echo(
        &self,
        platform: Platform,
        channel: &str,
        display_name: &str,
        body: &str,
        is_test: bool,
    ) -> Result<(), EngineError> {
        let roles = AuthorRoles {
            broadcaster: true,
            ..AuthorRoles::default()
        };
        let emotes = self.inner.emotes.read().await;
        let highlight_keywords = self
            .inner
            .config
            .read()
            .await
            .filters
            .highlight_keywords
            .clone();
        let (segments, parsed_hl) =
            MessageParser::parse(body, &emotes, &highlight_keywords, &roles);
        drop(emotes);

        let ev = ChatEvent::Message(Box::new(ChatMessage {
            id: format!("out-{}", Uuid::new_v4()),
            platform,
            channel: channel.to_owned(),
            author: Author {
                display_name: display_name.to_owned(),
                login: display_name.to_lowercase(),
                color: Some("#E0912B".into()),
                badges: vec![Badge {
                    id: "broadcaster".into(),
                    label: "Host".into(),
                    icon_url: None,
                    kind: BadgeKind::Broadcaster,
                }],
                roles,
            },
            segments,
            raw_text: body.to_owned(),
            timestamp: Utc::now(),
            reply_to: None,
            highlight: parsed_hl,
            hidden: false,
            is_test,
        }));
        self.inner
            .event_tx
            .send(ev)
            .await
            .map_err(|_| EngineError::InvalidInput("engine event loop stopped".into()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn moderate_chat(
        &self,
        platform: Platform,
        channel: &str,
        action: ModerationCommandKind,
        message_id: Option<String>,
        username: Option<String>,
        duration_secs: Option<u64>,
        reason: Option<String>,
        is_test: bool,
    ) -> Result<(), EngineError> {
        let clean_reason = reason.unwrap_or_default().trim().to_owned();

        if !is_test {
            if platform != Platform::Twitch {
                return Err(EngineError::InvalidInput(
                    "Прямая модерация через API сейчас поддерживается только для Twitch.".into(),
                ));
            }
            let target_channel = channel.trim().trim_start_matches('#').to_lowercase();
            let cfg = {
                let guard = self.inner.config.read().await;
                guard
                    .channels
                    .iter()
                    .find(|c| {
                        c.platform == Platform::Twitch
                            && c.channel.trim().trim_start_matches('#').eq_ignore_ascii_case(&target_channel)
                            && c.token.as_deref().is_some_and(|t| !t.trim().is_empty())
                            && c.client_id.as_deref().is_some_and(|id| !id.trim().is_empty())
                    })
                    .cloned()
                    .or_else(|| {
                        guard
                            .channels
                            .iter()
                            .find(|c| {
                                c.platform == Platform::Twitch
                                    && c.token.as_deref().is_some_and(|t| !t.trim().is_empty())
                                    && c.client_id.as_deref().is_some_and(|id| !id.trim().is_empty())
                            })
                            .cloned()
                    })
            }
            .ok_or_else(|| {
                EngineError::InvalidInput(
                    "Для модерации Twitch укажите OAuth-токен и Client ID в настройках канала.".into(),
                )
            })?;

            let token = cfg.token.as_deref().unwrap_or("");
            let client_id = cfg.client_id.as_deref().unwrap_or("");
            let api_channel = if target_channel.is_empty() {
                cfg.channel.as_str()
            } else {
                target_channel.as_str()
            };
            let helix = TwitchHelixClient::new()
                .map_err(|e| EngineError::ActionFailed(e.to_string()))?;

            match action {
                ModerationCommandKind::DeleteMessage => {
                    let mid = message_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| EngineError::InvalidInput("Не указан ID сообщения.".into()))?;
                    helix
                        .delete_message(api_channel, mid, token, client_id)
                        .await
                        .map_err(|e| EngineError::ActionFailed(e.to_string()))?;
                }
                ModerationCommandKind::Timeout => {
                    let user = username
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| EngineError::InvalidInput("Не указан логин пользователя.".into()))?;
                    let dur = duration_secs.unwrap_or(600).clamp(1, 1_209_600);
                    helix
                        .ban_or_timeout_user(api_channel, user, Some(dur), &clean_reason, token, client_id)
                        .await
                        .map_err(|e| EngineError::ActionFailed(e.to_string()))?;
                }
                ModerationCommandKind::Ban => {
                    let user = username
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| EngineError::InvalidInput("Не указан логин пользователя.".into()))?;
                    helix
                        .ban_or_timeout_user(api_channel, user, None, &clean_reason, token, client_id)
                        .await
                        .map_err(|e| EngineError::ActionFailed(e.to_string()))?;
                }
            }
        }

        let (mod_kind, target_user, dur_out, desc) = match action {
            ModerationCommandKind::DeleteMessage => {
                let mid = message_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| EngineError::InvalidInput("Не указан ID сообщения.".into()))?;
                self.hide_message(mid).await;
                let who = username.clone().unwrap_or_else(|| "зритель".into());
                (
                    ModerationActionKind::MessageDeleted,
                    username,
                    None,
                    format!(
                        "Вы удалили сообщение ({who}){}",
                        if is_test { " (тест)" } else { "" }
                    ),
                )
            }
            ModerationCommandKind::Timeout => {
                let user = username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| EngineError::InvalidInput("Не указан логин пользователя.".into()))?;
                let dur = duration_secs.unwrap_or(600).clamp(1, 1_209_600);
                self.inner.buffer.write().await.hide_by_user(None, user);
                self.inner.history.hide_by_user(user.to_owned()).await;
                let _ = self
                    .inner
                    .broadcast_tx
                    .send(EngineEvent::UserMuted {
                        username: user.to_owned(),
                    });
                (
                    ModerationActionKind::UserTimedOut,
                    Some(user.to_owned()),
                    Some(dur),
                    format!(
                        "Таймаут {user} на {dur} сек{}",
                        if is_test { " (тест)" } else { "" }
                    ),
                )
            }
            ModerationCommandKind::Ban => {
                let user = username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| EngineError::InvalidInput("Не указан логин пользователя.".into()))?;
                self.inner.buffer.write().await.hide_by_user(None, user);
                self.inner.history.hide_by_user(user.to_owned()).await;
                let _ = self
                    .inner
                    .broadcast_tx
                    .send(EngineEvent::UserMuted {
                        username: user.to_owned(),
                    });
                (
                    ModerationActionKind::UserBanned,
                    Some(user.to_owned()),
                    None,
                    format!(
                        "Бан пользователя {user}{}",
                        if is_test { " (тест)" } else { "" }
                    ),
                )
            }
        };

        let _ = self
            .inner
            .event_tx
            .send(ChatEvent::Moderation(ModerationEvent {
                id: format!("mod-out-{}", Uuid::new_v4()),
                platform,
                channel: channel.to_owned(),
                kind: mod_kind,
                target_user,
                moderator: Some("вы".into()),
                duration_secs: dur_out,
                reason: desc,
                audience: EventAudience::StreamerOnly,
                timestamp: Utc::now(),
                is_test,
            }))
            .await;

        Ok(())
    }

    pub async fn export_chat(&self, format: ExportFormat) -> String {
        self.inner.buffer.read().await.export(format)
    }

    pub async fn shutdown(&self) {
        let tokens: Vec<CancellationToken> = self
            .inner
            .active_tokens
            .lock()
            .await
            .drain()
            .map(|(_, tok)| tok)
            .collect();
        for tok in tokens {
            tok.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_path() -> PathBuf {
        std::env::temp_dir()
            .join(format!("tallychat-eng-{}", Uuid::new_v4()))
            .join("config.json")
    }

    #[tokio::test]
    async fn engine_supports_test_message_pin_hide_and_export() {
        let path = temp_config_path();
        let engine = AppEngine::new(path.clone()).expect("engine");
        engine
            .send_test_message(Platform::Twitch, "alice".into(), "Привет из теста".into())
            .await
            .expect("send");

        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let snap = engine.snapshot().await;
        assert_eq!(snap.events.len(), 1);
        assert_eq!(snap.persisted_history_count, 1);

        let msg_id = match &snap.events[0] {
            ChatEvent::Message(m) => m.id.clone(),
            _ => panic!("expected message"),
        };

        let pinned = engine.pin_message(&msg_id).await.expect("pin");
        assert_eq!(pinned.id, msg_id);

        let txt = engine.export_chat(ExportFormat::Txt).await;
        assert!(txt.contains("Привет из теста"));

        engine.hide_message(&msg_id).await;
        let txt_after = engine.export_chat(ExportFormat::Txt).await;
        assert!(!txt_after.contains("Привет из теста"));

        engine.shutdown().await;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[tokio::test]
    async fn engine_applies_command_filter() {
        let path = temp_config_path();
        let engine = AppEngine::new(path.clone()).expect("engine");
        engine
            .update_filters(FilterConfig {
                hide_commands: true,
                ..FilterConfig::default()
            })
            .await
            .expect("filters");

        engine
            .send_test_message(Platform::Twitch, "bot".into(), "!discord".into())
            .await
            .expect("send");

        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let snap = engine.snapshot().await;
        assert!(snap.events.is_empty());

        engine.shutdown().await;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[tokio::test]
    async fn viewer_counts_aggregate_and_clear_on_disconnect() {
        let path = temp_config_path();
        let engine = AppEngine::new(path.clone()).expect("engine");
        let _ = engine
            .inner
            .event_tx
            .send(ChatEvent::ViewerCountUpdated {
                connector_id: "c1".into(),
                platform: Platform::Twitch,
                channel: "one".into(),
                count: 100,
                is_live: true,
                is_test: false,
            })
            .await;
        let _ = engine
            .inner
            .event_tx
            .send(ChatEvent::ViewerCountUpdated {
                connector_id: "c2".into(),
                platform: Platform::YouTube,
                channel: "two".into(),
                count: 250,
                is_live: true,
                is_test: false,
            })
            .await;
        let _ = engine
            .inner
            .event_tx
            .send(ChatEvent::ViewerCountUpdated {
                connector_id: "c3".into(),
                platform: Platform::Kick,
                channel: "three".into(),
                count: 99,
                is_live: false,
                is_test: false,
            })
            .await;

        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let snap = engine.snapshot().await;
        assert_eq!(snap.viewers.len(), 3);
        assert_eq!(snap.total_viewers, 350);
        assert!(snap.events.is_empty());

        let _ = engine
            .inner
            .event_tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: "c1".into(),
                platform: Platform::Twitch,
                channel: "one".into(),
                state: ConnectorState::Disconnected,
                updated_at: Utc::now(),
            }))
            .await;
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let snap2 = engine.snapshot().await;
        assert_eq!(snap2.total_viewers, 250);
        assert_eq!(snap2.viewers.len(), 2);

        engine.shutdown().await;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[tokio::test]
    async fn send_chat_message_simulator_and_twitch_token_guard() {
        let path = temp_config_path();
        let engine = AppEngine::new(path.clone()).expect("engine");
        let sim = engine
            .add_channel(ConnectorConfig {
                id: "sim-send".into(),
                platform: Platform::Simulator,
                label: "Sim".into(),
                channel: "room".into(),
                token: None,
                client_id: None,
                enabled: false,
                simulator_interval_ms: None,
            })
            .await
            .expect("add sim");

        engine
            .send_chat_message(&sim.id, "Привет из композера".into())
            .await
            .expect("sim send");
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let snap = engine.snapshot().await;
        assert!(snap.events.iter().any(|e| matches!(
            e,
            ChatEvent::Message(m) if m.raw_text == "Привет из композера" && m.is_test
        )));

        let tw = engine
            .add_channel(ConnectorConfig {
                id: "tw-notok".into(),
                platform: Platform::Twitch,
                label: "TW".into(),
                channel: "example".into(),
                token: None,
                client_id: None,
                enabled: false,
                simulator_interval_ms: None,
            })
            .await
            .expect("add tw");
        let err = engine
            .send_chat_message(&tw.id, "hello".into())
            .await
            .expect_err("should require token");
        assert!(err.to_string().contains("OAuth"));

        engine.shutdown().await;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[tokio::test]
    async fn moderate_chat_test_mode_deletes_and_logs_streamer_only() {
        let path = temp_config_path();
        let engine = AppEngine::new(path.clone()).expect("engine");
        engine
            .send_test_message(Platform::Twitch, "spammer".into(), "test spam".into())
            .await
            .expect("send test");
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let msg_id = match &engine.snapshot().await.events[0] {
            ChatEvent::Message(m) => m.id.clone(),
            _ => panic!("expected message"),
        };

        engine
            .moderate_chat(
                Platform::Twitch,
                "preview",
                ModerationCommandKind::DeleteMessage,
                Some(msg_id.clone()),
                Some("spammer".into()),
                None,
                None,
                true,
            )
            .await
            .expect("delete");
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;

        let snap = engine.snapshot().await;
        assert!(snap.events.iter().any(|e| matches!(
            e,
            ChatEvent::Message(m) if m.id == msg_id && m.hidden
        )));
        assert!(snap.events.iter().any(|e| matches!(
            e,
            ChatEvent::Moderation(m)
                if m.audience == EventAudience::StreamerOnly
                    && m.kind == ModerationActionKind::MessageDeleted
                    && m.is_test
        )));

        engine.shutdown().await;
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }
}
