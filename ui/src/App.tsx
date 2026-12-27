import { useCallback, useEffect, useState } from "react";
import { api, subscribeEngineEvents } from "./api/client";
import type {
  AppConfig,
  ChannelViewers,
  ChatEvent,
  ChatMessage,
  ConnectorConfig,
  ConnectorStatus,
  EngineEvent,
  ExportFormat,
  FilterConfig,
  ModerationCommandKind,
  OverlayConfig,
  Platform,
  UiScale,
  UiTheme,
} from "./api/types";
import { AppShell, type ViewId } from "./components/AppShell";
import { ChannelsView } from "./views/ChannelsView";
import { FiltersSettingsView } from "./views/FiltersSettingsView";
import { LiveStreamView } from "./views/LiveStreamView";
import { OverlayView } from "./views/OverlayView";

const DEFAULT_CONFIG: AppConfig = {
  channels: [],
  filters: {
    hide_commands: false,
    muted_words: [],
    ignored_users: [],
    hidden_platforms: [],
    highlight_keywords: [],
    min_donation_amount: 0,
    show_donations: true,
    show_mod_actions_locally: true,
    show_channel_events_in_overlay: true,
  },
  overlay: {
    port: 48120,
    theme: "broadcast-lower-third",
    font_size_px: 16,
    max_messages: 12,
    fade_after_secs: 0,
    show_timestamps: true,
    show_platform_badges: true,
    custom_css: "",
    message_bg_color: "#181A1E",
    message_bg_opacity: 86,
    chat_bg_color: "#111214",
    chat_bg_opacity: 0,
    text_color: "#F2F0EB",
    use_author_colors: true,
    message_radius_px: 6,
    message_gap_px: 6,
    message_padding_px: 10,
    show_message_border: true,
    border_color: "#2C3038",
    show_role_badges: true,
    layout_mode: "inline",
    message_animation: "slide-up",
    apply_to_desktop: true,
  },
  ui_theme: "dark",
  ui_scale: "comfortable",
  always_on_top: false,
  compact_mode: false,
};

function triggerDownload(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

export function App() {
  const [view, setView] = useState<ViewId>("live");
  const [collapsed, setCollapsed] = useState(false);
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [events, setEvents] = useState<ChatEvent[]>([]);
  const [statuses, setStatuses] = useState<ConnectorStatus[]>([]);
  const [pinnedMessage, setPinnedMessage] = useState<ChatMessage | null>(null);
  const [overlayClients, setOverlayClients] = useState(0);
  const [emoteCount, setEmoteCount] = useState(0);
  const [viewers, setViewers] = useState<ChannelViewers[]>([]);
  const [totalViewers, setTotalViewers] = useState(0);
  const [persistedCount, setPersistedCount] = useState(0);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", config.ui_theme);
  }, [config.ui_theme]);

  useEffect(() => {
    document.documentElement.setAttribute("data-scale", config.ui_scale || "comfortable");
  }, [config.ui_scale]);

  const handlePreferences = useCallback(
    async (
      uiTheme: UiTheme,
      alwaysOnTop: boolean,
      compactMode: boolean,
      uiScale: UiScale = config.ui_scale
    ) => {
      setConfig((prev) => ({
        ...prev,
        ui_theme: uiTheme,
        always_on_top: alwaysOnTop,
        compact_mode: compactMode,
        ui_scale: uiScale,
      }));
      if (compactMode) setView("live");
      try {
        await api.updatePreferences(uiTheme, alwaysOnTop, compactMode, uiScale);
      } catch {
        // keep local UI state responsive
      }
    },
    [config.ui_scale]
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && config.compact_mode) {
        void handlePreferences(config.ui_theme, config.always_on_top, false, config.ui_scale);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [config.compact_mode, config.ui_theme, config.always_on_top, config.ui_scale, handlePreferences]);

  const applySnapshot = useCallback((snap: Awaited<ReturnType<typeof api.getSnapshot>>) => {
    setConfig({
      ...snap.config,
      ui_scale: snap.config.ui_scale ?? "comfortable",
      overlay: {
        ...snap.config.overlay,
        message_animation: snap.config.overlay.message_animation ?? "slide-up",
      },
    });
    setEvents(snap.events);
    setStatuses(snap.statuses);
    setPinnedMessage(snap.pinned_message);
    setOverlayClients(snap.overlay_clients);
    setEmoteCount(snap.emote_count ?? 0);
    setViewers(snap.viewers ?? []);
    setTotalViewers(snap.total_viewers ?? 0);
    setPersistedCount(snap.persisted_history_count ?? 0);
    setLoadError(null);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const snap = await api.getSnapshot();
      applySnapshot(snap);
    } catch (err) {
      setLoadError(
        err instanceof Error
          ? `Нет связи с локальным ядром TallyChat: ${err.message}`
          : "Нет связи с локальным ядром TallyChat."
      );
    } finally {
      setLoading(false);
    }
  }, [applySnapshot]);

  useEffect(() => {
    void refresh();
    const unsubscribe = subscribeEngineEvents((packet: EngineEvent) => {
      switch (packet.kind) {
        case "snapshot":
          applySnapshot(packet.data);
          setLoading(false);
          break;
        case "config_updated":
          setConfig({
            ...packet.data,
            ui_scale: packet.data.ui_scale ?? "comfortable",
            overlay: {
              ...packet.data.overlay,
              message_animation: packet.data.overlay.message_animation ?? "slide-up",
            },
          });
          break;
        case "pinned_changed":
          setPinnedMessage(packet.data.message);
          break;
        case "message_hidden":
          setEvents((prev) =>
            prev.map((ev) =>
              ev.type === "message" && ev.id === packet.data.message_id
                ? { ...ev, hidden: true }
                : ev
            )
          );
          break;
        case "user_muted": {
          const target = packet.data.username.toLowerCase();
          setEvents((prev) =>
            prev.map((ev) =>
              ev.type === "message" && ev.author.login.toLowerCase() === target
                ? { ...ev, hidden: true }
                : ev
            )
          );
          break;
        }
        case "history_cleared":
          setEvents([]);
          setPinnedMessage(null);
          setPersistedCount(0);
          break;
        case "overlay_clients_changed":
          setOverlayClients(packet.data.count);
          break;
        case "emotes_loaded":
          setEmoteCount(packet.data.count);
          break;
        case "viewers_updated":
          setViewers(packet.data.channels);
          setTotalViewers(packet.data.total);
          break;
        case "chat": {
          const ev = packet.data;
          if (ev.type === "connection_changed") {
            setStatuses((prev) => {
              const filtered = prev.filter((s) => s.connector_id !== ev.connector_id);
              return [...filtered, ev];
            });
          } else if (ev.type === "message_deleted") {
            setEvents((prev) =>
              prev.map((item) =>
                item.type === "message" && item.id === ev.message_id
                  ? { ...item, hidden: true }
                  : item
              )
            );
          } else if (ev.type === "user_timed_out") {
            const target = ev.username.toLowerCase();
            setEvents((prev) =>
              prev.map((item) =>
                item.type === "message" && item.author.login.toLowerCase() === target
                  ? { ...item, hidden: true }
                  : item
              )
            );
          } else {
            setEvents((prev) => [...prev.slice(-999), ev]);
            setPersistedCount((c) => c + 1);
          }
          break;
        }
      }
    });

    return unsubscribe;
  }, [applySnapshot, refresh]);

  const connectedCount = statuses.filter((s) => s.state.state === "connected").length;

  const handleToggleTheme = () => {
    const nextTheme: UiTheme = config.ui_theme === "dark" ? "light" : "dark";
    void handlePreferences(nextTheme, config.always_on_top, config.compact_mode, config.ui_scale);
  };

  const handleStartSimulator = async () => {
    const existing = config.channels.find((ch) => ch.platform === "simulator");
    if (existing) {
      await api.connectChannel(existing.id);
      return;
    }
    await api.addChannel({
      id: "",
      platform: "simulator",
      label: "Локальный симулятор",
      channel: "preview",
      token: null,
      client_id: null,
      enabled: true,
      simulator_interval_ms: 2200,
    });
  };

  const handleAddChannel = async (channel: ConnectorConfig) => {
    await api.addChannel(channel);
    await refresh();
  };

  const handleRemoveChannel = async (id: string) => {
    await api.removeChannel(id);
    await refresh();
  };

  const handleUpdateFilters = async (filters: FilterConfig) => {
    await api.updateFilters(filters);
    setConfig((prev) => ({ ...prev, filters }));
  };

  const handleUpdateOverlay = async (overlay: OverlayConfig) => {
    await api.updateOverlay(overlay);
    setConfig((prev) => ({ ...prev, overlay }));
  };

  const handleExport = async (format: ExportFormat) => {
    const content = await api.exportChat(format);
    const mime = format === "json" ? "application/json;charset=utf-8" : "text/plain;charset=utf-8";
    triggerDownload(`tallychat-export.${format}`, content, mime);
  };

  const activeView: ViewId = config.compact_mode ? "live" : view;

  return (
    <AppShell
      activeView={activeView}
      onSelectView={setView}
      collapsed={collapsed}
      onToggleCollapse={() => setCollapsed((c) => !c)}
      theme={config.ui_theme}
      onToggleTheme={handleToggleTheme}
      connectedCount={connectedCount}
      channelsCount={config.channels.length}
      overlayClients={overlayClients}
      emoteCount={emoteCount}
      viewers={viewers}
      totalViewers={totalViewers}
      hasMessages={events.length > 0}
      compactMode={config.compact_mode}
      alwaysOnTop={config.always_on_top}
      onToggleCompact={() =>
        void handlePreferences(
          config.ui_theme,
          config.always_on_top,
          !config.compact_mode,
          config.ui_scale
        )
      }
      onToggleAlwaysOnTop={() =>
        void handlePreferences(
          config.ui_theme,
          !config.always_on_top,
          config.compact_mode,
          config.ui_scale
        )
      }
      onClearHistory={() => api.clearHistory()}
    >
      {loadError && (
        <div className="error-banner" role="alert">
          <span>{loadError}</span>
          <button type="button" className="btn btn-sm" onClick={() => void refresh()}>
            Повторить
          </button>
        </div>
      )}

      {activeView === "live" && (
        <LiveStreamView
          events={events}
          channels={config.channels}
          statuses={statuses}
          pinnedMessage={pinnedMessage}
          overlay={config.overlay}
          filters={config.filters}
          overlayClients={overlayClients}
          compactMode={config.compact_mode}
          loading={loading}
          onPinMessage={(id) => api.pinMessage(id)}
          onUnpinMessage={() => api.unpinMessage()}
          onHideMessage={(id) => api.hideMessage(id)}
          onMuteAuthor={(user) => api.muteAuthor(user)}
          onClearHistory={() => api.clearHistory()}
          onSendChatMessage={(channelId, text) => api.sendChatMessage(channelId, text)}
          onModerateChat={(payload: {
            platform: Platform;
            channel: string;
            action: ModerationCommandKind;
            message_id?: string | null;
            username?: string | null;
            duration_secs?: number | null;
            reason?: string | null;
            is_test: boolean;
          }) => api.moderateChat(payload)}
          onSendTestMessage={(p: Platform, author: string, text: string) =>
            api.sendTestMessage(p, author, text)
          }
          onStartSimulator={handleStartSimulator}
          onOpenChannels={() => setView("channels")}
          onRetryChannel={(id) => api.connectChannel(id)}
        />
      )}

      {activeView === "channels" && (
        <ChannelsView
          channels={config.channels}
          statuses={statuses}
          onAddChannel={handleAddChannel}
          onRemoveChannel={handleRemoveChannel}
          onConnectChannel={(id) => api.connectChannel(id)}
          onDisconnectChannel={(id) => api.disconnectChannel(id)}
        />
      )}

      {activeView === "overlay" && (
        <OverlayView
          overlay={config.overlay}
          overlayClients={overlayClients}
          onUpdateOverlay={handleUpdateOverlay}
          onSendTestMessage={(p, author, text) => api.sendTestMessage(p, author, text)}
        />
      )}

      {activeView === "filters" && (
        <FiltersSettingsView
          filters={config.filters}
          theme={config.ui_theme}
          uiScale={config.ui_scale}
          alwaysOnTop={config.always_on_top}
          compactMode={config.compact_mode}
          persistedCount={persistedCount}
          onUpdateFilters={handleUpdateFilters}
          onUpdatePreferences={handlePreferences}
          onExportChat={handleExport}
          onClearHistory={() => api.clearHistory()}
        />
      )}
    </AppShell>
  );
}
