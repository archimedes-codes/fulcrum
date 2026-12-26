import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { ReactElement } from "react";
import { CheckIcon, CopyIcon } from "lucide-react";
import { getAppInfo } from "@/lib/version";
import {
  getAutoCheck,
  getLastCheckedAt,
  getPhase,
  restartApp,
  runCheck,
  runInstall,
  setAutoCheck,
  subscribe,
  type Phase,
} from "@/lib/updateStore";
import { AgentMarkdown } from "@/components/AgentMarkdown";
import OpenAnchor from "@/components/OpenAnchor";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { IpcErrorLine } from "@/components/IpcErrorLine";
import { relativeTimeFromInstant } from "@/lib/sessionTime";
import { resolveReleaseNotesHref } from "@/lib/releaseNotes";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
} from "./primitives";

/** Bytes → a human size (`1.2 MB`, `806 KB`, `4096 B`). */
function bytes(n: number): string {
  if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} B`;
}

/** The "last checked" line: the Session list's relative-time buckets, with a
 * fixed word for a check that has never answered. */
function lastCheckedLabel(at: number | null): string {
  if (at === null) return "Never checked";
  return `Last checked ${relativeTimeFromInstant(at, Date.now())}`;
}
/**
 * The Updates section: the running version, the manual check, the install flow,
 * the automatic-check switch and the last-checked line.
 *
 * This component is a PROJECTION of the shared updater store (`lib/updateStore`),
 * with no updater state of its own: a remount reads whatever the store has
 * reached, so navigating away and back shows the same phase it showed before.
 * The only local state is the version string, a per-mount read of our own binary.
 *
 * Mounting the section still asks the server nothing. The background check is
 * started by `App`, not here, so a section that is never opened still checks on
 * its 12-hour cadence and the offer it finds is waiting when the user comes back.
 */
export default function UpdateSection(): ReactElement {
  // The version + platform rows' only source (`getAppInfo` — the same read the
  // rest of the settings use; there is no second version string in the UI).
  const [version, setVersion] = useState<string | null>(null);
  const [platform, setPlatform] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const copiedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const phase = useSyncExternalStore(subscribe, getPhase);
  // The switch and the last-checked line both read the store, so a background
  // answer re-renders the line and a toggle re-renders the switch.
  const autoCheck = useSyncExternalStore(subscribe, getAutoCheck);
  const lastCheckedAt = useSyncExternalStore(subscribe, getLastCheckedAt);

  useEffect(() => {
    // Reading our OWN version is not a network check, so it is safe on mount —
    // and a failure here just leaves the row without a number (never a lie).
    let alive = true;
    getAppInfo()
      .then((info) => {
        if (alive) {
          setVersion(info.version);
          setPlatform(info.platform);
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
      if (copiedTimerRef.current !== null) {
        clearTimeout(copiedTimerRef.current);
      }
    };
  }, []);

  const handleCopyDiagnostics = () => {
    const payload = JSON.stringify(
      {
        app: "Fulcrum",
        version: version ?? "unknown",
        platform: platform ?? "unknown",
        autoUpdateCheck: autoCheck,
        updatePhase: phase.kind,
      },
      null,
      2,
    );
    void navigator.clipboard?.writeText(payload).catch(() => {});
    setCopied(true);
    if (copiedTimerRef.current !== null) {
      clearTimeout(copiedTimerRef.current);
    }
    copiedTimerRef.current = setTimeout(() => {
      setCopied(false);
      copiedTimerRef.current = null;
    }, 2000);
  };

  return (
    <div className="space-y-4">
      <SettingsGroupCard>
        <SettingsRow
          settingId="updates.version"
          label="Version"
          description="The build you are running."
          control={<SettingsBadge>{version ?? "unknown"}</SettingsBadge>}
        />
        <SettingsRow
          settingId="updates.check"
          label="Updates"
          description="Fulcrum checks for updates in the background. Nothing is downloaded without a click."
          detail={<UpdateStatus phase={phase} />}
          control={
            <UpdateControl
              phase={phase}
              onCheck={() => {
                void runCheck({ silent: false });
              }}
              onInstall={(available, notes, releaseUrl) => {
                void runInstall(available, notes, releaseUrl);
              }}
              onRestart={restartApp}
            />
          }
        />
        {phase.kind === "installing" ? <UpdateProgressRow phase={phase} /> : null}
        <SettingsRow
          settingId="updates.auto-check"
          label="Check for updates automatically"
          description="Every 12 hours. Updates are never downloaded or installed without your click."
          control={
            <Switch
              checked={autoCheck}
              aria-label="Check for updates automatically"
              onCheckedChange={setAutoCheck}
            />
          }
        />
        <SettingsDataRow>
          <p className="text-ui-base text-foreground-subtle">
            {lastCheckedLabel(lastCheckedAt)}
          </p>
        </SettingsDataRow>
      </SettingsGroupCard>

      <SettingsGroupCard>
        <SettingsRow
          settingId="updates.diagnostics"
          label="Diagnostics"
          description={`Fulcrum ${version ?? "unknown"} · Platform: ${platform ?? "unknown"}. Copies a redacted summary for bug reports.`}
          control={
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={handleCopyDiagnostics}
            >
              {copied ? (
                <>
                  <CheckIcon className="size-3.5" />
                  Copied
                </>
              ) : (
                <>
                  <CopyIcon className="size-3.5" />
                  Copy diagnostics
                </>
              )}
            </Button>
          }
        />
      </SettingsGroupCard>
    </div>
  );
}

/** The status line under the control — one place, so the up-to-date and
 * could-not-check sentences cannot be rendered at the same time. */
function UpdateStatus({ phase }: { phase: Phase }): ReactElement | null {
  switch (phase.kind) {
    case "upToDate":
      return <p className="text-ui-base text-foreground-subtle">You are up to date.</p>;
    case "available":
      return (
        <div className="space-y-1">
          <p className="text-ui-base text-foreground">
            Version {phase.version} is available.
          </p>
          {phase.notes ? (
            // The release body is markdown (ADR 0121), so it goes through the
            // SAME renderer the transcript and the Task artifact reader use — a
            // changelog's headings and lists read as a changelog. Capped and
            // scrolled, so a long body cannot push the install button off screen.
            // Its relative links resolve against the release's repository per link,
            // so a code sample that merely LOOKS like a link is left as code.
            <div className="mt-2 max-h-64 overflow-y-auto">
              <AgentMarkdown
                text={phase.notes}
                resolveLink={(dest) => resolveReleaseNotesHref(dest, phase.releaseUrl)}
              />
            </div>
          ) : null}
          {phase.releaseUrl ? (
            <OpenAnchor
              href={phase.releaseUrl}
              className="text-ui-base text-primary hover:underline"
            >
              View on GitHub ↗
            </OpenAnchor>
          ) : null}
          {phase.error ? (
            // Distinct from a failed CHECK: the endpoint answered, the install
            // is what broke (a deb transaction, a signature, a full disk).
            <IpcErrorLine
              error={`Installing the update failed: ${phase.error}`}
              className="text-ui-base"
            />
          ) : null}
        </div>
      );
    case "checkFailed":
      // The conflation the type exists to prevent, made visible: "I could not
      // ask" is never worded like "it said no".
      return (
        <IpcErrorLine
          error={`Could not reach the update server: ${phase.error}`}
          className="text-ui-base"
        />
      );
    case "downloaded":
      return (
        <p className="text-ui-base text-foreground-subtle">
          Version {phase.version} is installed — restart to finish.
        </p>
      );
    case "restarting":
      return (
        <p className="text-ui-base text-foreground-subtle">
          Restarting — the window is closing.
        </p>
      );
    default:
      return null;
  }
}

/** The action button (and the announced install state, which is the LAST thing
 * Windows users ever read). */
function UpdateControl({
  phase,
  onCheck,
  onInstall,
  onRestart,
}: {
  phase: Phase;
  onCheck: () => void;
  onInstall: (version: string, notes: string | null, releaseUrl: string | null) => void;
  onRestart: () => void;
}): ReactElement {
  switch (phase.kind) {
    case "checking":
      return (
        <Button type="button" variant="outline" disabled>
          Checking…
        </Button>
      );
    case "available":
      return (
        <Button
          type="button"
          onClick={() => {
            onInstall(phase.version, phase.notes, phase.releaseUrl);
          }}
        >
          Install update
        </Button>
      );
    case "installing":
      // The Windows terminal state, and it has to be right on its own: the
      // process dies mid-install there, so this line IS the outcome message.
      return (
        <Button type="button" variant="outline" disabled>
          Installing…
        </Button>
      );
    case "downloaded":
      return (
        <Button type="button" onClick={onRestart}>
          Restart to finish
        </Button>
      );
    case "restarting":
      return (
        <Button type="button" variant="outline" disabled>
          Restarting…
        </Button>
      );
    default:
      return (
        <Button type="button" variant="outline" onClick={onCheck}>
          Check for updates
        </Button>
      );
  }
}

/** The download progress row (rendered only while installing). */
function UpdateProgressRow({
  phase,
}: {
  phase: Extract<Phase, { kind: "installing" }>;
}): ReactElement {
  // The copy that must PAINT before the await: on Windows the installer takes
  // the window with it, so this sentence is the whole success message there.
  const announced = "Installing — this window will close when the installer starts.";

  if (phase.progress === null) {
    return <p className="px-4 py-3 text-ui-base text-foreground-subtle">{announced}</p>;
  }

  const { downloaded, total } = phase.progress;
  // No `Content-Length` (a chunked or gzipped response) means no denominator:
  // an indeterminate bar plus a byte count, NEVER a `NaN%`.
  const percent = total && total > 0 ? Math.min(100, Math.floor((downloaded / total) * 100)) : null;

  return (
    // Task C8: like `GeneralSection`'s enabled-tools row, this hand-rolled the
    // shell without `first:border-t-0` — and for the same reason the reset is
    // inert here: the progress row is the card's LAST child, rendered after the
    // section's two `SettingsRow`s, so `:first-child` never matched it.
    <SettingsDataRow>
      <p className="text-ui-base text-foreground-subtle">{announced}</p>
      <div
        className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-surface"
        role="progressbar"
        aria-valuemin={percent === null ? undefined : 0}
        aria-valuemax={percent === null ? undefined : 100}
        aria-valuenow={percent ?? undefined}
      >
        {/* No denominator → a pulsing full-width track: it says "moving, size
            unknown", which a 0%-width bar would not. */}
        <div
          className={
            percent === null
              ? "h-full w-full animate-pulse bg-primary opacity-60"
              : "h-full bg-primary"
          }
          style={percent === null ? undefined : { width: `${percent}%` }}
        />
      </div>
      <p className="mt-1 text-ui-base text-foreground-subtle">
        {percent === null
          ? `${bytes(downloaded)} downloaded`
          : `${percent}% of ${bytes(total as number)}`}
      </p>
    </SettingsDataRow>
  );
}
