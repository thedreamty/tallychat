import { useState } from "react";
import type { Badge } from "../api/types";

interface BadgeIconProps {
  badge: Badge;
  size?: number;
}

export function BadgeIcon({ badge, size = 15 }: BadgeIconProps) {
  const [imgFailed, setImgFailed] = useState(false);

  if (badge.icon_url && !imgFailed) {
    return (
      <span
        className="badge-icon"
        title={badge.label}
        aria-label={badge.label}
        style={{ width: size, height: size }}
      >
        <img
          src={badge.icon_url}
          alt={badge.label}
          width={size}
          height={size}
          onError={() => setImgFailed(true)}
        />
      </span>
    );
  }

  return (
    <span
      className="badge-icon"
      title={badge.label}
      aria-label={badge.label}
      style={{ width: size, height: size }}
    >
      <svg viewBox="0 0 20 20" width={size} height={size} aria-hidden="true">
        {badge.kind === "broadcaster" && (
          <>
            <rect x="1" y="1" width="18" height="18" rx="4" fill="#E03E3E" />
            <path fill="#FFFFFF" d="M4.5 7h7.5v6H4.5zM12.5 8.8l3-1.8v6l-3-1.8z" />
          </>
        )}
        {badge.kind === "moderator" && (
          <>
            <rect x="1" y="1" width="18" height="18" rx="4" fill="#2FA866" />
            <path
              fill="#FFFFFF"
              d="M10 4l5 2v4c0 3-2.1 5.3-5 6-2.9-.7-5-3-5-6V6l5-2z"
            />
          </>
        )}
        {badge.kind === "vip" && (
          <>
            <rect x="1" y="1" width="18" height="18" rx="4" fill="#E005B9" />
            <path fill="#FFFFFF" d="M10 4.5l4.8 4L10 15.5l-4.8-7 4.8-4z" />
          </>
        )}
        {(badge.kind === "subscriber" || badge.kind === "founder") && (
          <>
            <rect x="1" y="1" width="18" height="18" rx="4" fill="#7B4CE2" />
            <path
              fill="#FFFFFF"
              d="M10 4l1.7 3.6 3.9.5-2.9 2.7.8 3.9-3.5-2-3.5 2 .8-3.9L4.4 8.1l3.9-.5L10 4z"
            />
          </>
        )}
        {badge.kind === "partner" && (
          <>
            <rect x="1" y="1" width="18" height="18" rx="4" fill="#9146FF" />
            <path
              fill="none"
              stroke="#FFFFFF"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeLinejoin="round"
              d="M6 10.3l2.7 2.7L14 7.5"
            />
          </>
        )}
        {badge.kind === "custom" && <circle cx="10" cy="10" r="7" fill="#6B7280" />}
      </svg>
    </span>
  );
}
