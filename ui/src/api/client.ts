import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  ConnectorConfig,
  EngineEvent,
  EngineSnapshot,
  ExportFormat,
  FilterConfig,
  ModerationCommandKind,
  OverlayConfig,
  Platform,
  UiScale,
  UiTheme,
} from "./types";

export const GITHUB_REPO_URL = "https://github.com/thedreamty/tallychat";

const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const apiBase = (): string => {
  if (isTauri()) {
    return "http://127.0.0.1:48120";
  }
  return "";
};

export const overlayBaseUrl = (port: number): string => {
  if (typeof window !== "undefined" && !isTauri() && window.location.origin.startsWith("http")) {
    return window.location.origin;
  }
  return `http://127.0.0.1:${port}`;
};

async function httpRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${apiBase()}${path}`, {
    ...init,
    headers: {
      "Content-Type": "application/json",
      ...(init?.headers ?? {}),
    },
  });
  if (!res.ok) {
    let message = `HTTP ${res.status}`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) message = data.error;
    } catch {
      // keep HTTP status fallback
    }
    throw new Error(message);
  }
  if (res.status === 204 || res.status === 202) {
    return undefined as T;
  }
  return (await res.json()) as T;
}

export const api = {
  getSnapshot: (): Promise<EngineSnapshot> =>
    isTauri() ? invoke<EngineSnapshot>("get_snapshot") : httpRequest<EngineSnapshot>("/api/snapshot"),

  addChannel: (channel: ConnectorConfig): Promise<ConnectorConfig> =>
    isTauri()
      ? invoke<ConnectorConfig>("add_channel", { channel })
      : httpRequest<ConnectorConfig>("/api/channels", {
          method: "POST",
          body: JSON.stringify(channel),
        }),

  updateChannel: (channel: ConnectorConfig): Promise<void> =>
    isTauri()
      ? invoke<void>("update_channel", { channel })
      : httpRequest<void>(`/api/channels/${encodeURIComponent(channel.id)}`, {
          method: "PUT",
          body: JSON.stringify(channel),
        }),

  removeChannel: (id: string): Promise<void> =>
    isTauri()
      ? invoke<void>("remove_channel", { id })
      : httpRequest<void>(`/api/channels/${encodeURIComponent(id)}`, {
          method: "DELETE",
        }),

  connectChannel: (id: string): Promise<void> =>
    isTauri()
      ? invoke<void>("connect_channel", { id })
      : httpRequest<void>(`/api/channels/${encodeURIComponent(id)}/connect`, {
          method: "POST",
        }),

  disconnectChannel: (id: string): Promise<void> =>
    isTauri()
      ? invoke<void>("disconnect_channel", { id })
      : httpRequest<void>(`/api/channels/${encodeURIComponent(id)}/disconnect`, {
          method: "POST",
        }),

  updateFilters: (filters: FilterConfig): Promise<void> =>
    isTauri()
      ? invoke<void>("update_filters", { filters })
      : httpRequest<void>("/api/filters", {
          method: "PUT",
          body: JSON.stringify(filters),
        }),

  updateOverlay: (overlay: OverlayConfig): Promise<void> =>
    isTauri()
      ? invoke<void>("update_overlay", { overlay })
      : httpRequest<void>("/api/overlay", {
          method: "PUT",
          body: JSON.stringify(overlay),
        }),

  updatePreferences: (
    uiTheme: UiTheme,
    alwaysOnTop: boolean,
    compactMode: boolean,
    uiScale: UiScale
  ): Promise<void> =>
    isTauri()
      ? invoke<void>("update_preferences", { uiTheme, alwaysOnTop, compactMode, uiScale })
      : httpRequest<void>("/api/preferences", {
          method: "PUT",
          body: JSON.stringify({
            ui_theme: uiTheme,
            always_on_top: alwaysOnTop,
            compact_mode: compactMode,
            ui_scale: uiScale,
          }),
        }),

  pinMessage: (messageId: string): Promise<void> =>
    isTauri()
      ? invoke<void>("pin_message", { messageId })
      : httpRequest<void>(`/api/messages/${encodeURIComponent(messageId)}/pin`, {
          method: "POST",
        }),

  unpinMessage: (): Promise<void> =>
    isTauri()
      ? invoke<void>("unpin_message")
      : httpRequest<void>("/api/messages/unpin", { method: "POST" }),

  hideMessage: (messageId: string): Promise<void> =>
    isTauri()
      ? invoke<void>("hide_message", { messageId })
      : httpRequest<void>(`/api/messages/${encodeURIComponent(messageId)}/hide`, {
          method: "POST",
        }),

  muteAuthor: (username: string): Promise<void> =>
    isTauri()
      ? invoke<void>("mute_author", { username })
      : httpRequest<void>("/api/users/mute", {
          method: "POST",
          body: JSON.stringify({ username }),
        }),

  clearHistory: (): Promise<void> =>
    isTauri()
      ? invoke<void>("clear_history")
      : httpRequest<void>("/api/history/clear", { method: "POST" }),

  sendChatMessage: (channelId: string, text: string): Promise<void> =>
    isTauri()
      ? invoke<void>("send_chat_message", { channelId, text })
      : httpRequest<void>("/api/chat/send", {
          method: "POST",
          body: JSON.stringify({ channel_id: channelId, text }),
        }),

  moderateChat: (payload: {
    platform: Platform;
    channel: string;
    action: ModerationCommandKind;
    message_id?: string | null;
    username?: string | null;
    duration_secs?: number | null;
    reason?: string | null;
    is_test: boolean;
  }): Promise<void> =>
    isTauri()
      ? invoke<void>("moderate_chat", {
          platform: payload.platform,
          channel: payload.channel,
          action: payload.action,
          messageId: payload.message_id ?? null,
          username: payload.username ?? null,
          durationSecs: payload.duration_secs ?? null,
          reason: payload.reason ?? null,
          isTest: payload.is_test,
        })
      : httpRequest<void>("/api/moderation/action", {
          method: "POST",
          body: JSON.stringify(payload),
        }),

  sendTestMessage: (platform: Platform, author: string, text: string): Promise<void> =>
    isTauri()
      ? invoke<void>("send_test_message", { platform, author, text })
      : httpRequest<void>("/api/test/message", {
          method: "POST",
          body: JSON.stringify({ platform, author, text }),
        }),

  exportChat: async (format: ExportFormat): Promise<string> => {
    if (isTauri()) {
      return invoke<string>("export_chat", { format });
    }
    const res = await fetch(`${apiBase()}/api/export?format=${format}`);
    if (!res.ok) {
      throw new Error(`HTTP ${res.status}`);
    }
    return res.text();
  },

  openGithubRepo: async (): Promise<void> => {
    if (isTauri()) {
      await invoke<void>("open_github_repo");
      return;
    }
    window.open(GITHUB_REPO_URL, "_blank", "noopener,noreferrer");
  },
};

export function subscribeEngineEvents(
  onEvent: (event: EngineEvent) => void,
  onDisconnect?: () => void
): () => void {
  if (isTauri()) {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    listen<EngineEvent>("tally://event", (ev) => onEvent(ev.payload)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }

  let closed = false;
  let socket: WebSocket | null = null;
  let timer: number | null = null;

  const connect = () => {
    if (closed) return;
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    socket = new WebSocket(`${proto}//${window.location.host}/ws`);
    socket.onmessage = (msg) => {
      try {
        const parsed = JSON.parse(msg.data) as EngineEvent;
        onEvent(parsed);
      } catch {
        // ignore malformed packets
      }
    };
    socket.onclose = () => {
      if (closed) return;
      onDisconnect?.();
      timer = window.setTimeout(connect, 2000);
    };
  };

  connect();
  return () => {
    closed = true;
    if (timer !== null) window.clearTimeout(timer);
    socket?.close();
  };
}
