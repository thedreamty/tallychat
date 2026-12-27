import type { ReactNode } from "react";
import { api } from "../api/client";
import type { ChannelViewers, UiTheme } from "../api/types";
import {
  IconBroadcast,
  IconChannels,
  IconCollapse,
  IconGitHub,
  IconOverlay,
  IconSliders,
  IconTheme,
} from "./Icons";
import { TitleBar } from "./TitleBar";

export type ViewId = "live" | "channels" | "overlay" | "filters";

interface AppShellProps {
  activeView: ViewId;
  onSelectView: (view: ViewId) => void;
  collapsed: boolean;
  onToggleCollapse: () => void;
  theme: UiTheme;
  onToggleTheme: () => void;
  connectedCount: number;
  channelsCount: number;
  overlayClients: number;
  emoteCount: number;
  viewers: ChannelViewers[];
  totalViewers: number;
  hasMessages: boolean;
  compactMode: boolean;
  alwaysOnTop: boolean;
  onToggleCompact: () => void;
  onToggleAlwaysOnTop: () => void;
  onClearHistory: () => Promise<void>;
  children: ReactNode;
}

const NAV_GROUPS: Array<{
  label: string;
  items: Array<{ id: ViewId; label: string; shortLabel: string; icon: ReactNode }>;
}> = [
  {
    label: "ЭФИР",
    items: [
      { id: "live", label: "Чат эфира", shortLabel: "Чат", icon: <IconBroadcast size={20} /> },
      { id: "channels", label: "Каналы", shortLabel: "Каналы", icon: <IconChannels size={20} /> },
    ],
  },
  {
    label: "СТУДИЯ",
    items: [
      { id: "overlay", label: "OBS и вид чата", shortLabel: "OBS", icon: <IconOverlay size={20} /> },
      {
        id: "filters",
        label: "Фильтры и настройки",
        shortLabel: "Настройки",
        icon: <IconSliders size={20} />,
      },
    ],
  },
];

export function AppShell({
  activeView,
  onSelectView,
  collapsed,
  onToggleCollapse,
  theme,
  onToggleTheme,
  connectedCount,
  channelsCount,
  overlayClients,
  emoteCount,
  viewers,
  totalViewers,
  hasMessages,
  compactMode,
  alwaysOnTop,
  onToggleCompact,
  onToggleAlwaysOnTop,
  onClearHistory,
  children,
}: AppShellProps) {
  const flatItems = NAV_GROUPS.flatMap((g) => g.items);

  return (
    <div className={`window-frame${compactMode ? " compact-mode" : ""}`}>
      <TitleBar
        connectedCount={connectedCount}
        emoteCount={emoteCount}
        viewers={viewers}
        totalViewers={totalViewers}
        compactMode={compactMode}
        alwaysOnTop={alwaysOnTop}
        hasMessages={hasMessages}
        onToggleCompact={onToggleCompact}
        onToggleAlwaysOnTop={onToggleAlwaysOnTop}
        onClearHistory={onClearHistory}
      />

      <div className={`app-shell${collapsed ? " rail-collapsed" : ""}${compactMode ? " compact-mode" : ""}`}>
        {!compactMode && (
          <aside className="nav-rail" aria-label="Основная навигация">
            <div className="brand-row">
              <span className="nav-group-label" style={{ padding: 0 }}>
                НАВИГАЦИЯ
              </span>
              <button
                type="button"
                className="icon-btn"
                onClick={onToggleCollapse}
                aria-expanded={!collapsed}
                aria-label={collapsed ? "Развернуть панель навигации" : "Свернуть панель навигации"}
                title={collapsed ? "Развернуть панель" : "Свернуть панель"}
              >
                <IconCollapse size={18} />
              </button>
            </div>

            <nav className="nav-groups" aria-label="Разделы консоли">
              {NAV_GROUPS.map((group) => (
                <div className="nav-group" key={group.label}>
                  <div className="nav-group-label">{group.label}</div>
                  {group.items.map((item) => {
                    const isActive = activeView === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        className={`nav-item${isActive ? " active" : ""}`}
                        aria-current={isActive ? "page" : undefined}
                        aria-label={item.label}
                        title={collapsed ? item.label : undefined}
                        onClick={() => onSelectView(item.id)}
                      >
                        {item.icon}
                        <span className="nav-label">{item.label}</span>
                        {item.id === "channels" && (connectedCount > 0 || channelsCount > 0) && (
                          <span className={`nav-badge${connectedCount > 0 ? " live" : ""}`}>
                            {connectedCount > 0 ? connectedCount : channelsCount}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              ))}
            </nav>

            <div className="rail-footer">
              <div
                className="rail-status"
                title={`Подключено каналов: ${connectedCount}, OBS клиентов: ${overlayClients}`}
              >
                <span className={`tally-dot${connectedCount > 0 ? " live" : ""}`} aria-hidden="true" />
                <span className="rail-status-text mono">
                  {connectedCount > 0 ? `В эфире: ${connectedCount}` : "Офлайн"}
                  {" · "}OBS: {overlayClients}
                </span>
              </div>

              <div className="rail-utility-row">
                <button
                  type="button"
                  className="btn btn-sm"
                  style={{ flex: 1, minWidth: 0 }}
                  onClick={onToggleTheme}
                  aria-label={theme === "dark" ? "Включить светлую тему" : "Включить тёмную тему"}
                  title={theme === "dark" ? "Светлая тема" : "Тёмная тема"}
                >
                  <IconTheme size={16} />
                  {!collapsed && <span>{theme === "dark" ? "Светлая" : "Тёмная"}</span>}
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  style={{ padding: "0 9px" }}
                  onClick={() => void api.openGithubRepo()}
                  aria-label="Открыть TallyChat на GitHub"
                  title="GitHub: thedreamty/tallychat"
                >
                  <IconGitHub size={16} />
                </button>
              </div>
            </div>
          </aside>
        )}

        <main className="main-stage">{children}</main>

        {!compactMode && (
          <nav className="bottom-nav" aria-label="Мобильная навигация">
            {flatItems.map((item) => {
              const isActive = activeView === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={`bottom-nav-item${isActive ? " active" : ""}`}
                  aria-current={isActive ? "page" : undefined}
                  onClick={() => onSelectView(item.id)}
                >
                  {item.icon}
                  <span>{item.shortLabel}</span>
                </button>
              );
            })}
          </nav>
        )}
      </div>
    </div>
  );
}
