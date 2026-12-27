import type { Platform } from "../api/types";

interface PlatformIconProps {
  platform: Platform;
  size?: number;
}

export function PlatformIcon({ platform, size = 14 }: PlatformIconProps) {
  switch (platform) {
    case "twitch":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size}>
            <path
              fill="#9146FF"
              d="M11.571 4.714h1.715v5.143H11.57zm4.714 0h1.714v5.143h-1.714zM6 0L1.714 4.286v15.428h5.143V24l4.286-4.286h3.428L22.286 12V0zm14.571 11.143l-3.428 3.428h-3.428l-3 3v-3H6.857V1.714h13.714Z"
            />
          </svg>
        </span>
      );
    case "you_tube":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size}>
            <path
              fill="#FF0000"
              d="M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z"
            />
          </svg>
        </span>
      );
    case "kick":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size}>
            <path
              fill="#53FC18"
              d="M1.333 0h8v5.333H12V2.667h2.667V0h8v8H20v2.667h-2.667v2.666H20V16h2.667v8h-8v-2.667H12v-2.666H9.333V24h-8Z"
            />
          </svg>
        </span>
      );
    case "vk_video":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size}>
            <rect x="1" y="1" width="22" height="22" rx="5.5" fill="#0077FF" />
            <path
              fill="#FFFFFF"
              d="M9.5 7.6v8.8a1 1 0 0 0 1.52.85l7.15-4.4a1 1 0 0 0 0-1.7l-7.15-4.4a1 1 0 0 0-1.52.85Z"
            />
          </svg>
        </span>
      );
    case "donation_alerts":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size}>
            <path
              fill="#F57507"
              d="M12 2.5a1.5 1.5 0 0 0-1.5 1.5v.7A6.2 6.2 0 0 0 5.5 10.8v4.1L3.7 17a.9.9 0 0 0 .68 1.5h15.24a.9.9 0 0 0 .68-1.5l-1.8-2.1v-4.1a6.2 6.2 0 0 0-5-6.1V4a1.5 1.5 0 0 0-1.5-1.5Zm-2.4 17.5a2.4 2.4 0 0 0 4.8 0H9.6Z"
            />
          </svg>
        </span>
      );
    case "simulator":
      return (
        <span className="plat-icon" aria-hidden="true" style={{ width: size, height: size }}>
          <svg viewBox="0 0 24 24" width={size} height={size} fill="none">
            <rect
              x="2.5"
              y="4.5"
              width="19"
              height="15"
              rx="2.5"
              stroke="var(--text-muted)"
              strokeWidth="2"
            />
            <polyline
              points="6,12 9.5,12 11,8.5 13,15.5 14.5,12 18,12"
              stroke="var(--text-muted)"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </span>
      );
  }
}
