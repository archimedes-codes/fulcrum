import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Calendar, Clock } from "lucide-react";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";
import {
  Popover,
  PopoverAnchor,
  PopoverContent,
  PopoverTrigger,
} from "../ui/popover";
import { Switch } from "../ui/switch";

export interface SnoozePreset {
  id: string;
  label: string;
  sublabel: string;
  untilMs: number;
}

function formatPresetTime(date: Date, includeWeekday = false): string {
  const time = date.toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
  if (!includeWeekday) return time;
  const day = date.toLocaleDateString(undefined, { weekday: "short" });
  return `${day}, ${time}`;
}

export function buildSnoozePresets(now = new Date()): SnoozePreset[] {
  const presets: SnoozePreset[] = [];

  if (now.getHours() < 17) {
    const laterToday = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate(),
      18,
      0,
      0,
      0,
    );
    presets.push({
      id: "later-today",
      label: "Later today",
      sublabel: formatPresetTime(laterToday),
      untilMs: laterToday.getTime(),
    });
  } else {
    const inThreeHours = new Date(now.getTime() + 3 * 60 * 60 * 1000);
    inThreeHours.setSeconds(0, 0);
    presets.push({
      id: "in-3-hours",
      label: "In 3 hours",
      sublabel: formatPresetTime(inThreeHours),
      untilMs: inThreeHours.getTime(),
    });
  }

  const tomorrow = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + 1,
    9,
    0,
    0,
    0,
  );
  presets.push({
    id: "tomorrow",
    label: "Tomorrow",
    sublabel: formatPresetTime(tomorrow, true),
    untilMs: tomorrow.getTime(),
  });

  const tomorrowEvening = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + 1,
    18,
    0,
    0,
    0,
  );
  presets.push({
    id: "tomorrow-evening",
    label: "Tomorrow evening",
    sublabel: formatPresetTime(tomorrowEvening, true),
    untilMs: tomorrowEvening.getTime(),
  });

  const day = now.getDay();
  if (day !== 0 && day !== 6) {
    const daysToSat = 6 - day;
    const weekend = new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() + daysToSat,
      9,
      0,
      0,
      0,
    );
    presets.push({
      id: "this-weekend",
      label: "This weekend",
      sublabel: formatPresetTime(weekend, true),
      untilMs: weekend.getTime(),
    });
  }

  const daysToMon = ((8 - day) % 7) || 7;
  const nextWeek = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + daysToMon,
    9,
    0,
    0,
    0,
  );
  presets.push({
    id: "next-week",
    label: "Next week",
    sublabel: formatPresetTime(nextWeek, true),
    untilMs: nextWeek.getTime(),
  });

  return presets;
}

function defaultCustomDate(now: Date): string {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export interface MailSnoozeMenuProps {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  onSelect: (untilMs: number, noReply: boolean) => void;
  trigger?: ReactNode;
  anchor?: ReactNode;
  align?: "start" | "center" | "end";
  side?: "top" | "right" | "bottom" | "left";
  className?: string;
}

export default function MailSnoozeMenu({
  open,
  onOpenChange,
  onSelect,
  trigger,
  anchor,
  align = "start",
  side = "bottom",
  className,
}: MailSnoozeMenuProps) {
  const [internalOpen, setInternalOpen] = useState(false);
  const isControlled = open !== undefined;
  const resolvedOpen = isControlled ? open : internalOpen;

  const setOpen = (next: boolean) => {
    if (!isControlled) setInternalOpen(next);
    onOpenChange?.(next);
  };

  const now = useMemo(() => new Date(), [resolvedOpen]);
  const presets = useMemo(() => buildSnoozePresets(now), [now]);

  const [noReply, setNoReply] = useState(false);
  const [customDate, setCustomDate] = useState(() => defaultCustomDate(now));
  const [customTime, setCustomTime] = useState("09:00");

  useEffect(() => {
    if (resolvedOpen) {
      setCustomDate(defaultCustomDate(new Date()));
    }
  }, [resolvedOpen]);

  const customUntilMs = useMemo(() => {
    if (!customDate || !customTime) return null;
    const parsed = new Date(`${customDate}T${customTime}`);
    const ms = parsed.getTime();
    if (Number.isNaN(ms) || ms <= Date.now()) return null;
    return ms;
  }, [customDate, customTime]);

  const handleChoose = (untilMs: number) => {
    onSelect(untilMs, noReply);
    setOpen(false);
  };

  return (
    <Popover open={resolvedOpen} onOpenChange={setOpen}>
      {trigger ? <PopoverTrigger asChild>{trigger}</PopoverTrigger> : null}
      {anchor ? <PopoverAnchor asChild>{anchor}</PopoverAnchor> : null}
      <PopoverContent
        align={align}
        side={side}
        data-testid="mail-snooze-menu"
        className={cn("w-68 p-2.5", className)}
      >
        <div className="mb-1.5 flex items-center gap-1.5 px-2 py-1 text-ui-xs font-semibold uppercase tracking-wide text-foreground-subtlest">
          <Clock className="size-3.5" />
          <span>Snooze until…</span>
        </div>

        <div className="flex flex-col gap-0.5">
          {presets.map((preset) => (
            <button
              key={preset.id}
              type="button"
              data-testid={`mail-snooze-preset-${preset.id}`}
              onClick={() => handleChoose(preset.untilMs)}
              className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-ui-sm text-foreground transition-colors hover:bg-surface-hover"
            >
              <span className="font-medium">{preset.label}</span>
              <span className="m3-tabular text-ui-xs text-foreground-subtle">
                {preset.sublabel}
              </span>
            </button>
          ))}
        </div>

        <div className="my-2 border-t border-m3-outline-variant/70" />

        <div className="flex flex-col gap-2 px-1">
          <div className="flex items-center gap-1.5 text-ui-xs font-medium text-foreground-subtle">
            <Calendar className="size-3.5" />
            <span>Custom date &amp; time</span>
          </div>
          <div className="flex items-center gap-1.5">
            <input
              type="date"
              aria-label="Snooze date"
              value={customDate}
              onChange={(e) => setCustomDate(e.target.value)}
              className="h-8 min-w-0 flex-1 rounded-lg border border-border bg-surface px-2 text-ui-xs text-foreground"
            />
            <input
              type="time"
              aria-label="Snooze time"
              value={customTime}
              onChange={(e) => setCustomTime(e.target.value)}
              className="h-8 w-24 rounded-lg border border-border bg-surface px-2 text-ui-xs text-foreground"
            />
          </div>
          <Button
            type="button"
            variant="tonal"
            size="sm"
            disabled={customUntilMs === null}
            onClick={() => {
              if (customUntilMs !== null) handleChoose(customUntilMs);
            }}
            className="w-full"
          >
            Snooze
          </Button>
        </div>

        <div className="my-2 border-t border-m3-outline-variant/70" />

        <label className="flex cursor-pointer items-center justify-between gap-2 px-1 py-0.5 text-ui-xs text-foreground-subtle">
          <span>Only if no reply</span>
          <Switch
            size="sm"
            checked={noReply}
            onCheckedChange={setNoReply}
            aria-label="Only if no reply"
          />
        </label>
      </PopoverContent>
    </Popover>
  );
}
