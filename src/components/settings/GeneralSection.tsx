import type { ReactElement } from "react";
import { Check } from "lucide-react";
import type { AppSettings, ModelDto } from "@/lib/tauri";
import { cn } from "@/components/lib/utils";
import ModelPicker from "@/components/ModelPicker";
import { modelItemsFromCatalog } from "@/components/ModelPickerDialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { alertSoundUrl, playAlertCue } from "@/lib/alertSound";
import { SettingsDataRow, SettingsGroupCard, SettingsRow } from "./primitives";
import LinuxCompatCard from "./LinuxCompatCard";

/** The General section's props (every piece of state stays in `SettingsPage`). */
interface GeneralSectionProps {
  settings: AppSettings | null;
  models: ModelDto[];
  /** The native harness's tool names (the enabled-tools checkbox list). */
  tools: string[];
  /** The immediate-save pattern. */
  onSave: (patch: Partial<AppSettings>) => void;
  /** Toggle one tool in the enabled-tools list (immediate save). */
  onToggleTool: (name: string) => void;
  /** Re-trigger the guided onboarding flow from Step 1. */
  onRunOnboarding?: () => void;
  /** The OS (`getAppInfo().platform`); the Linux compatibility card renders only
   *  on `"linux"`. `null`/absent until known = not offered. */
  platform?: string | null;
}

/**
 * The delay options the attention-alert select offers, in SECONDS (the wire
 * unit — the `s` suffix is UI-only). 15 is the backend default
 * (`default_attention_delay_secs`); the others bracket it. Deliberately NOT a
 * union type: a hand-edited `settings.json` is a real producer and there is no
 * clamping layer, so a value outside this list is a value the UI must still
 * display (see the `SelectValue` children below).
 */
const ATTENTION_DELAYS: number[] = [5, 15, 30, 60];

/** The dropdown's options, in display order. Deliberately NOT a union type: a hand-edited
 *  `settings.json` is a real producer and there is no clamping layer, so an id outside this list
 *  must still render as stored (see the `SelectValue` children, and `ATTENTION_DELAYS` above). */
const ALERT_SOUNDS: { value: string; label: string }[] = [
  { value: "system", label: "System default" },
  { value: "none", label: "None" },
  { value: "pop", label: "Message pop" },
  { value: "chime", label: "Chime" },
  { value: "mention", label: "Mention" },
  { value: "alert", label: "Alert" },
];

/** The General section: session naming / attention alerts / tools. */
export default function GeneralSection({
  settings,
  models,
  tools,
  onSave,
  onToggleTool,
  onRunOnboarding,
  platform,
}: GeneralSectionProps): ReactElement | null {
  if (settings === null) return null;
  return (
    <div className="space-y-4">
    <SettingsGroupCard>
      {/* Session naming (the port of pi's `/fulcrum` naming controls):
          the master switch, then the model the title request uses. The
          copy carries the once-only rule — naming NEVER overwrites a name
          a session already has, so turning it back on cannot relabel an
          existing session. `sessionNamingReasoning` stays JSON-only by
          decision (pi keeps it JSON-only too). */}
      <SettingsRow
        label="Name sessions automatically"
        description="A short model-written name for each session after its first exchange. A session keeps the name it already has — naming never overwrites one."
        control={
          <Switch
            checked={settings.sessionNamingEnabled}
            aria-label="Name sessions automatically"
            onCheckedChange={(checked) =>
              onSave({ sessionNamingEnabled: checked })
            }
          />
        }
      />
      <SettingsRow
        label="Session naming model"
        description="Model used to write session titles (the session's own model when unset)"
        control={
          // The SHARED `ModelPicker` again (the "Default model" row's
          // shape): the same catalog derivation + the unset row, whose
          // value `""` saves `sessionNamingModel: null` (= the session's
          // own model). The `placeholder` repeats that row's name because
          // an unset picker renders the PLACEHOLDER, not the matched item
          // (`ModelPicker` short-circuits on `value === ""`) — without it
          // the trigger would be an empty box. `label` is the trigger's
          // accessible name (the component sets `aria-label={label}`).
          <ModelPicker
            label="Session naming model"
            value={settings.sessionNamingModel ?? ""}
            placeholder="Session's own model"
            items={[
              ...modelItemsFromCatalog(
                models.map((model) => `${model.provider}/${model.id}`),
                settings.providers,
              ),
              { value: "", name: "Session's own model" },
            ]}
            onSelect={(value) =>
              onSave({ sessionNamingModel: value === "" ? null : value })
            }
          />
        }
      />
      {/* The attention alerts (ADR 0038/0039): the OS notification raised when
          a session has been paused on you — a run that finished, or a gate
          awaiting an answer — for longer than the delay below. The copy states
          the two suppressions, because they are the feature: nothing fires
          while you are in the window, and any keystroke, click or scroll
          cancels a pending alert. Per-trigger toggles are deliberately absent
          (one switch, app-wide). */}
      <SettingsRow
        label="Alert when the app is waiting on you"
        description="An alert when a session has been waiting on you — finished, or needing an answer — for longer than the delay below. Nothing is sent while this window is focused, and typing, clicking or scrolling here cancels a pending alert."
        control={
          <Switch
            checked={settings.attentionAlertsEnabled}
            aria-label="Alert when the app is waiting on you"
            onCheckedChange={(checked) =>
              onSave({ attentionAlertsEnabled: checked })
            }
          />
        }
      />
      <SettingsRow
        label="Delay before alerting"
        description="How long a session must be waiting on you before the alert goes out. The delay is read when a countdown starts, so changing it does not re-time one already running."
        control={
          <Select
            value={`${settings.attentionAlertDelaySecs}s`}
            onValueChange={(value) =>
              onSave({
                attentionAlertDelaySecs: Number(value.replace("s", "")),
              })
            }
          >
            <SelectTrigger aria-label="Delay before alerting" className="w-48">
              <SelectValue>
                {/* A hand-edited `settings.json` can hold a delay outside this
                    list (there is no clamping layer on purpose), and Radix
                    renders the PLACEHOLDER for a value with no matching item —
                    an empty control would misrepresent what is saved. Name the
                    stored value instead, exactly as `PolicyRow` does for a
                    `sandboxed` shell off Linux. The value is untouched. */}
                {ATTENTION_DELAYS.includes(settings.attentionAlertDelaySecs)
                  ? undefined
                  : `${settings.attentionAlertDelaySecs}s`}
              </SelectValue>
            </SelectTrigger>
            <SelectContent>
              {ATTENTION_DELAYS.map((secs) => (
                <SelectItem key={secs} value={`${secs}s`}>
                  {`${secs}s`}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      {/* The alert's AUDIBLE cue (ADR 0133). The app plays the clip itself, and
          the copy says so: the notification server was deliberately told to be
          quiet, because an Attention alert can only fire while this window is
          UNFOCUSED — the user is looking elsewhere, so a silent banner is
          invisible by construction and the sound is the whole point of the event.
          The preview plays the SAME `/sounds/<id>.mp3` file an alert plays, which
          is why the row can honestly promise "the preview is the sound you will
          hear": both go through `lib/alertSound.ts`'s one preset map.

          `system` is the one option this app cannot honour — it means the
          notification server's own sound, which the app suppressed — so it
          previews nothing, and the button says `No sound to preview` rather than
          looking dead. `none` is an explicit silence and previews nothing for the
          same structural reason: `alertSoundUrl` has no entry for it. */}
      <SettingsRow
        label="Alert sound"
        description="The sound the app plays when an alert arrives, for the times you are not looking at this window. The app plays it itself rather than the system notification, so the cue arrives even when notifications are silent. Play preview plays the same file an alert plays."
        controlLayout="wide"
        control={
          <div className="flex w-full items-center justify-end gap-2">
            <Select
              value={settings.attentionAlertSound}
              onValueChange={(value) => {
                onSave({ attentionAlertSound: value });
                // The pick is HEARD at the moment it is made. Fire-and-forget:
                // a cue never blocks, and an id the map has no clip for plays
                // nothing without throwing (`playAlertCue` swallows it).
                playAlertCue(value);
              }}
            >
              <SelectTrigger aria-label="Alert sound" className="min-w-0 flex-1">
                <SelectValue>
                  {/* The no-clamping rule, copied from the delay row above: a
                      hand-edited `settings.json` can hold an id this list never
                      heard of, and Radix would render the PLACEHOLDER for a value
                      with no matching item. Name the stored value instead — the
                      document stays untouched either way, and `lib/alertSound.ts`
                      is the only place that decides silence. */}
                  {ALERT_SOUNDS.some(
                    (s) => s.value === settings.attentionAlertSound,
                  )
                    ? undefined
                    : settings.attentionAlertSound}
                </SelectValue>
              </SelectTrigger>
              <SelectContent>
                {ALERT_SOUNDS.map((sound) => (
                  <SelectItem key={sound.value} value={sound.value}>
                    {sound.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Button
              type="button"
              variant="tonal"
              className="shrink-0"
              onClick={() => playAlertCue(settings.attentionAlertSound)}
              // The one rule this button reads is the SAME lookup the cue player
              // uses, so "there is nothing to preview" can never disagree with
              // "pressing it does nothing".
              disabled={alertSoundUrl(settings.attentionAlertSound) === undefined}
            >
              {alertSoundUrl(settings.attentionAlertSound) === undefined
                ? "No sound to preview"
                : "Play preview"}
            </Button>
          </div>
        }
      />
      {/* Hide-to-tray (D5). THE `onCheckedChange` IS THE SAVE PATH — this row
          writes nothing else, and without it the switch would render and do
          nothing, which is the one failure this feature can have silently. The
          copy says plainly what turning it on does and where the way back is,
          because a Close button that stops quitting is the kind of change a
          person must be able to undo from memory.
          PLACED IN THE MAIN CARD, NOT the `platform === "linux"` card below: the
          setting is cross-platform (Windows and macOS have a tray and a close
          button too), and the Linux-only card is for env-var compatibility knobs
          that genuinely do not exist elsewhere.
          THE ROW IS NOT THE CARD'S LAST CHILD ANY MORE — see the `SettingsDataRow`
          note above about `first:border-t-0`; this row carries its own `border-t`
          from `SettingsRow`, so inserting it before that row leaves every
          sibling's rule intact. */}
      <SettingsRow
        label="Hide to tray instead of quitting"
        description="When this is on, closing the window hides it to the system tray instead of quitting, and the tray's menu is the way back — click the icon to show the window, or use its Quit item to close the app for real. Off by default: on some desktops there is no tray, and a hidden window with no icon to bring it back would be worse than quitting."
        control={
          <Switch
            checked={settings.closeToTray}
            aria-label="Hide to tray instead of quitting"
            onCheckedChange={(checked) => onSave({ closeToTray: checked })}
          />
        }
      />
      {/* Start at login (card #106). THE `onCheckedChange` IS THE SAVE PATH, exactly as the
          hide-to-tray row's is — without it the switch would render, move and persist nothing,
          which is the one failure this feature can have silently.
          THE COPY NAMES THE ARTEFACT, because this is the ONE setting in the app whose rollback
          leaves something on the user's disk that the app can no longer see: turning it off
          removes the login entry, but the app has no uninstall path of its own at all. */}
      <SettingsRow
        label="Start at login"
        description="When this is on, Fulcrum starts when you log in to your computer, and the change takes effect the next time you log in. On macOS and Windows it starts in the system tray instead of on screen — click the tray icon to show the window. On Linux it starts normally with its window shown, because a hidden window with no tray to bring it back would be unreachable. Turning this off removes the start-at-login entry."
        control={
          <Switch
            checked={settings.startAtLogin}
            aria-label="Start at login"
            onCheckedChange={(checked) => onSave({ startAtLogin: checked })}
          />
        }
      />
      {/* The enabled-tools list (the tool filter — `[]` = all tools: "none
          checked" is a valid, meaningful state, it means all).
          AS OF ADR 0102 / issue #183 D2 this list is the COMPOSED set: the
          engine's 19 **Engine tool**s ++ this repo's 7 **Host tool**s (the board
          and artifact verbs), which is what `list_tools` now returns and what the
          engine composes onto a Session from `StartEnv.host_tools`. Before that
          commit it read only the crate's `tool_specs()`, so the seven host verbs
          were advertised to the model and invisible here — un-disableable through
          `enabledTools`. They are deliberately NOT visually grouped or badged: a
          Host tool is a first-class tool on every surface the engine owns, and a
          second class of row would be a UI feature with no design behind it.
          Task C8: this row hand-rolled the settings data-row shell WITHOUT
          `first:border-t-0`, which C2 recorded as the reason it was not a
          drop-in `SettingsDataRow`. Checked rather than assumed: this row is the
          card's LAST child (after three `PolicyRow`s and eight `SettingsRow`s),
          so `first:` (`:first-child`) could never match and the missing reset was
          inert. The primitive's shell is therefore identical here. */}
      <SettingsDataRow>
        <div className="m3-title-small-emph text-foreground">
          Enabled tools
        </div>
        <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
          The tools new sessions start with — empty = all tools
        </div>
        {tools.length === 0 ? (
          <div className="mt-2.5 text-ui-sm text-foreground-subtlest">
            Loading…
          </div>
        ) : (
          /* M3 Expressive Filter Chips (8px corner, secondary-container selected
             fill + leading check) wrapping real checkboxes for full a11y parity. */
          <div className="mt-3 flex flex-wrap gap-1.5">
            {tools.map((name) => {
              const checked = settings.enabledTools.includes(name);
              return (
                <label
                  key={name}
                  className={cn(
                    "m3-morph-toggle inline-flex h-7 cursor-pointer select-none items-center gap-1.5 rounded-[8px] border px-2.5 text-ui-sm transition-[background-color,color,border-color,border-radius] duration-150 focus-within:ring-2 focus-within:ring-ring/50",
                    checked
                      ? "border-transparent bg-m3-secondary-container font-medium text-m3-on-secondary-container"
                      : "border-m3-outline-variant bg-m3-surface-low text-foreground hover:bg-hover",
                  )}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    aria-label={`Enable tool ${name}`}
                    onChange={() => onToggleTool(name)}
                    className="sr-only"
                  />
                  {checked ? <Check className="size-3.5 shrink-0" /> : null}
                  <span>{name}</span>
                </label>
              );
            })}
          </div>
        )}
      </SettingsDataRow>
    </SettingsGroupCard>
    {platform === "linux" && (
      <LinuxCompatCard settings={settings} onSave={onSave} />
    )}
    {onRunOnboarding && (
      <SettingsGroupCard>
        <SettingsRow
          label="Onboarding"
          description="Re-run the guided setup flow to configure a provider, pick a theme, review the default workflow, install starter skills, and open a space."
          control={
            <Button
              type="button"
              variant="tonal"
              onClick={onRunOnboarding}
            >
              Run onboarding
            </Button>
          }
        />
      </SettingsGroupCard>
    )}
    </div>
  );
}
