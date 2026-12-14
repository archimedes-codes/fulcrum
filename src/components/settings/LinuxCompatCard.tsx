import type { ReactElement } from "react";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import type { AppSettings, LinuxSettings } from "@/lib/tauri";
import { SettingsGroupCard, SettingsRow } from "./primitives";

/** What a fresh install gets (the Rust `LinuxSettings::default()`). */
export const DEFAULT_LINUX_SETTINGS: LinuxSettings = {
  displayBackend: "auto",
  webkitRenderer: "default",
  disableCompositing: false,
};

const DISPLAY_BACKENDS: { value: string; label: string }[] = [
  { value: "auto", label: "Automatic" },
  { value: "x11", label: "Force X11 (XWayland)" },
];

/** ONE renderer choice, not two switches: WebKit checks the DISABLE variable
 *  first and never reads FORCE_SHM when it is set, so offering both would let a
 *  person turn on a switch that does nothing. */
const RENDERERS: { value: string; label: string }[] = [
  { value: "default", label: "Default" },
  { value: "shm", label: "Shared memory (AMD / Intel)" },
  { value: "disable-dmabuf", label: "Disable DMABUF (NVIDIA)" },
];

/**
 * Linux-only compatibility switches for GTK / WebKitGTK. Rendered by
 * `GeneralSection` ONLY when the platform is `linux` — the variables mean
 * nothing elsewhere. They are read once at startup, so every row says so.
 * A stored value outside the lists renders as stored (the no-clamping rule used
 * by the other selects), never as an empty trigger.
 */
export default function LinuxCompatCard({
  settings,
  onSave,
}: {
  settings: AppSettings;
  onSave: (patch: Partial<AppSettings>) => void;
}): ReactElement {
  const linux = settings.linux ?? DEFAULT_LINUX_SETTINGS;
  const save = (patch: Partial<LinuxSettings>): void =>
    onSave({ linux: { ...linux, ...patch } });
  const stored = (
    value: string,
    options: { value: string }[],
  ): string | undefined =>
    options.some((o) => o.value === value) ? undefined : value;

  return (
    <SettingsGroupCard>
      <SettingsRow
        label="Display backend"
        description="Run through XWayland instead of native Wayland (GDK_BACKEND=x11). Try this if the window turns invisible on Wayland, common with AMD integrated graphics. Takes effect after restarting Fulcrum. A variable already set in your environment wins."
        control={
          <Select
            value={linux.displayBackend}
            onValueChange={(value) =>
              save({ displayBackend: value as LinuxSettings["displayBackend"] })
            }
          >
            <SelectTrigger aria-label="Display backend" className="w-48">
              <SelectValue>
                {stored(linux.displayBackend, DISPLAY_BACKENDS)}
              </SelectValue>
            </SelectTrigger>
            <SelectContent>
              {DISPLAY_BACKENDS.map((o) => (
                <SelectItem key={o.value} value={o.value}>
                  {o.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      <SettingsRow
        label="WebKit renderer"
        description="Workaround for GPU / WebKitGTK DMABUF problems (blank or crashing window). Shared memory keeps hardware acceleration; Disable DMABUF is the heavier fallback. Takes effect after restarting."
        control={
          <Select
            value={linux.webkitRenderer}
            onValueChange={(value) =>
              save({
                webkitRenderer: value as LinuxSettings["webkitRenderer"],
              })
            }
          >
            <SelectTrigger aria-label="WebKit renderer" className="w-48">
              <SelectValue>{stored(linux.webkitRenderer, RENDERERS)}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              {RENDERERS.map((o) => (
                <SelectItem key={o.value} value={o.value}>
                  {o.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      <SettingsRow
        label="Disable WebKit compositing"
        description="Last-resort fix for a window that paints nothing (WEBKIT_DISABLE_COMPOSITING_MODE=1). Slower. Takes effect after restarting."
        control={
          <Switch
            checked={linux.disableCompositing}
            aria-label="Disable WebKit compositing"
            onCheckedChange={(checked) => save({ disableCompositing: checked })}
          />
        }
      />
    </SettingsGroupCard>
  );
}
