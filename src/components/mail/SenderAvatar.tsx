import { cn } from "../lib/utils";

const AVATAR_TONES = [
  "bg-m3-primary-container text-m3-on-primary-container",
  "bg-m3-secondary-container text-m3-on-secondary-container",
  "bg-m3-tertiary-container text-m3-on-tertiary-container",
  "bg-m3-surface-highest text-foreground",
] as const;

function hashString(value: string): number {
  let hash = 0;
  for (let i = 0; i < value.length; i++) {
    hash = (hash * 31 + value.charCodeAt(i)) | 0;
  }
  return Math.abs(hash);
}

function initialsOf(label: string): string {
  const cleaned = label.replace(/[<>"'[\]()]/g, " ").trim();
  if (!cleaned) return "?";
  const parts = cleaned.split(/[\s@._-]+/).filter(Boolean);
  if (parts.length >= 2) {
    return `${parts[0]![0] ?? ""}${parts[1]![0] ?? ""}`.toUpperCase();
  }
  return (parts[0]?.slice(0, 2) ?? "?").toUpperCase();
}

export interface SenderAvatarProps {
  name?: string | null;
  email?: string | null;
  size?: "sm" | "md";
  unread?: boolean;
  className?: string;
}

/**
 * Circular M3 Expressive sender monogram avatar (per `lists.md`: circular
 * avatars for people/entities), deterministically mapped onto M3 tonal
 * container roles so every palette gets accessible, harmonious sender cues.
 */
export function SenderAvatar({
  name,
  email,
  size = "sm",
  unread = false,
  className,
}: SenderAvatarProps) {
  const seed = (email || name || "?").toLowerCase();
  const display = name?.trim() || email?.trim() || "?";
  const tone = AVATAR_TONES[hashString(seed) % AVATAR_TONES.length];

  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative inline-flex shrink-0 items-center justify-center rounded-full font-semibold select-none",
        size === "sm" ? "size-8 text-[11px]" : "size-9 text-xs",
        tone,
        className,
      )}
    >
      {initialsOf(display)}
      {unread ? (
        <span className="absolute -right-0.5 -top-0.5 size-2.5 rounded-full bg-brand ring-2 ring-chat" />
      ) : null}
    </span>
  );
}
