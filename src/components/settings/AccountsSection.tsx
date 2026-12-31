import { useEffect, useState, type FormEvent, type ReactElement } from "react";
import {
  KeyRoundIcon,
  MailIcon,
  RefreshCwIcon,
  ShieldCheckIcon,
  Trash2Icon,
} from "lucide-react";

import type {
  AccountSyncStatus,
  MailAccount,
  MailSettings,
} from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { cn } from "@/components/lib/utils";
import { MutedCaption } from "@/components/MutedCaption";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
} from "./primitives";

const SYNC_WINDOW_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "180", label: "180 days" },
  { value: "365", label: "1 year" },
  { value: "730", label: "2 years" },
  { value: "0", label: "All mail" },
];

const MAX_THREADS_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "500", label: "500 threads" },
  { value: "1000", label: "1,000 threads" },
  { value: "2500", label: "2,500 threads" },
  { value: "5000", label: "5,000 threads" },
];

const BLOB_CACHE_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "128", label: "128 MB" },
  { value: "256", label: "256 MB" },
  { value: "512", label: "512 MB" },
  { value: "1024", label: "1 GB" },
];

export const DEFAULT_MAIL_SETTINGS: MailSettings = {
  undoSendSecs: 8,
  defaultIdentityIds: {},
  translationModel: null,
  syncDays: 90,
  maxBootstrapThreads: 500,
  blobCacheMb: 256,
  autoSuggestSpaces: false,
  notifyNewMail: true,
  notificationActions: ["archive", "markRead"],
  markReadOnView: true,
  remoteImageAllowedDomains: [],
  remoteImagesEnabledByDefault: false,
  previewActions: ["archive", "star", "markRead", "junk"],
  swipeRight: "archive",
  swipeLeft: "snooze",
  swipeLeftFull: "trash",
  swipeMouseEnabled: false,
  markReadMode: "immediately",
  writeLikeMe: false,
  answerTokenLimit: 10_000,
  mailAiModel: null,
  lastTranslateLanguage: null,
  voiceAcknowledgedHosts: [],
  learnOnceAiClassifier: false,
  waitingReminderDays: 3,
  signatures: [],
  identitySignatureIds: {},
  threadMessageOrder: "oldestFirst",
};

/** Merge a potentially null or partial `MailSettings` over complete defaults. */
export function mergeMailSettings(
  settings: MailSettings | null | undefined,
): MailSettings {
  return {
    ...DEFAULT_MAIL_SETTINGS,
    ...(settings ?? {}),
  };
}

function formatProvider(provider: MailAccount["provider"]): string {
  return provider === "fastmailJmap" ? "Fastmail" : provider;
}

function formatAuthKind(authKind: MailAccount["authKind"]): string {
  return authKind === "oauth" ? "OAuth2" : "API Token";
}

function formatSyncStatus(status: AccountSyncStatus): string {
  switch (status) {
    case "idle":
      return "Synced";
    case "syncing":
      return "Syncing…";
    case "error":
      return "Error";
    case "authRequired":
      return "Auth required";
    case "tempLocked":
      return "Temp locked";
  }
}

function formatCredentialBackend(backend: string): string {
  const normalized = backend.toLowerCase();
  if (normalized.includes("keyring")) return "OS Keyring";
  if (normalized.includes("file") || normalized.includes("0600")) {
    return "0600 file";
  }
  return backend;
}

function formatLastSynced(lastSyncedAt: number | null): string {
  if (lastSyncedAt === null) return "Never synced";
  return `Last synced ${new Date(lastSyncedAt).toLocaleString()}`;
}

export default function AccountsSection({ connectionOnly = false }: { connectionOnly?: boolean }): ReactElement {
  const accounts = useMail((s) => s.accounts);
  const settings = useMail((s) => s.settings);
  const loading = useMail((s) => s.loading);
  const error = useMail((s) => s.error);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const connectFastmailOAuth = useMail((s) => s.connectFastmailOAuth);
  const connectApiToken = useMail((s) => s.connectApiToken);
  const disconnectAccount = useMail((s) => s.disconnectAccount);
  const syncNow = useMail((s) => s.syncNow);
  const saveSettings = useMail((s) => s.saveSettings);

  const [showTokenForm, setShowTokenForm] = useState(false);
  const [apiToken, setApiToken] = useState("");
  const [confirmDisconnectId, setConfirmDisconnectId] = useState<string | null>(
    null,
  );
  const [backfilling, setBackfilling] = useState(false);

  useEffect(() => {
    if (!loadedOnce && !useMail.getState().loading) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  const effectiveSettings = mergeMailSettings(settings);

  const handleTokenSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const trimmed = apiToken.trim();
    if (!trimmed) return;
    // Clear the token draft immediately on submit so the secret does not linger
    // in component state or the DOM while the connection request is in flight.
    setApiToken("");
    void connectApiToken(trimmed).then((account) => {
      if (account !== null) {
        setShowTokenForm(false);
      }
    });
  };

  const updateSyncSettings = async (patch: Partial<MailSettings>) => {
    const prev = effectiveSettings;
    const next: MailSettings = { ...prev, ...patch };
    const windowWidened =
      (next.syncDays === 0 && prev.syncDays !== 0) ||
      (prev.syncDays !== 0 && next.syncDays > prev.syncDays) ||
      next.maxBootstrapThreads > prev.maxBootstrapThreads;
    await saveSettings(next);
    if (windowWidened && accounts.length > 0) {
      setBackfilling(true);
      try {
        for (const acc of accounts) {
          await syncNow(acc.id);
        }
      } finally {
        setBackfilling(false);
      }
    }
  };

  return (
    <div className="space-y-4">
      {error ? (
        <div
          role="alert"
          className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-ui-sm text-destructive"
        >
          {error}
        </div>
      ) : null}

      <div data-setting-id="accounts.connect">
        <SettingsGroupCard>
          <div className={cn(connectionOnly ? "p-5" : "border-b border-border px-5 py-3.5")}>
            <div className="flex flex-wrap items-center justify-between gap-3">
              {!connectionOnly && (
                <div className="min-w-0">
                  <div className="m3-title-small-emph text-foreground">
                    Connected accounts
                  </div>
                  <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
                    Connect Fastmail accounts with OAuth2 or an API Token fallback.
                  </div>
                </div>
              )}
              <div className={cn(connectionOnly ? "mx-auto flex flex-wrap justify-center gap-3" : "flex flex-wrap items-center gap-2")}>
                <Button
                  type="button"
                  size="sm"
                  className={cn(connectionOnly ? "m3-label-large-emph h-12 px-5" : undefined)}
                  disabled={loading}
                  onClick={() => void connectFastmailOAuth()}
                >
                  <MailIcon className="size-3.5" />
                  Connect Fastmail (OAuth)
                </Button>
                <Button
                  type="button"
                  variant={connectionOnly ? "tonal" : "outline"}
                  size="sm"
                  className={cn(connectionOnly ? "m3-label-large h-12 px-5" : undefined)}
                  aria-expanded={showTokenForm}
                  onClick={() => {
                    setShowTokenForm((open) => !open);
                    setApiToken("");
                  }}
                >
                  <KeyRoundIcon className="size-3.5" />
                  Connect with API Token
                </Button>
              </div>
            </div>
          </div>

          {showTokenForm ? (
            <SettingsDataRow className="bg-surface/40">
              <form
                onSubmit={handleTokenSubmit}
                className="flex flex-wrap items-center gap-2"
              >
                <Input
                  type="password"
                  value={apiToken}
                  onChange={(event) => setApiToken(event.currentTarget.value)}
                  placeholder="fmu1-..."
                  aria-label="Fastmail API token"
                  autoComplete="off"
                  className="min-w-0 flex-1 sm:max-w-sm"
                />
                <Button
                  type="submit"
                  size="sm"
                  disabled={loading || apiToken.trim().length === 0}
                >
                  Connect
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setApiToken("");
                    setShowTokenForm(false);
                  }}
                >
                  Cancel
                </Button>
              </form>
              <MutedCaption as="p" className="mt-1.5">
                Create a Fastmail JMAP API token (fmu1-…) in Fastmail Settings →
                Privacy &amp; Security → Integrations.
              </MutedCaption>
            </SettingsDataRow>
          ) : null}

          {accounts.length === 0 ? connectionOnly ? null : (
            <SettingsDataRow>
              <MutedCaption as="p">
                No email accounts connected yet. Connect Fastmail via OAuth2 or
                paste an API Token above.
              </MutedCaption>
            </SettingsDataRow>
          ) : (
            accounts.map((account) => {
              const isSyncing = account.status === "syncing";
              const isConfirming = confirmDisconnectId === account.id;
              return (
                <SettingsDataRow key={account.id}>
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0 flex-1 space-y-1.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-ui-base font-medium text-foreground">
                          {account.email}
                        </span>
                        {account.displayName &&
                        account.displayName !== account.email ? (
                          <MutedCaption>{account.displayName}</MutedCaption>
                        ) : null}
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <SettingsBadge>
                          {formatProvider(account.provider)}
                        </SettingsBadge>
                        <SettingsBadge>
                          {formatAuthKind(account.authKind)}
                        </SettingsBadge>
                        <SettingsBadge title={account.lastError ?? undefined}>
                          {formatSyncStatus(account.status)}
                        </SettingsBadge>
                      </div>
                      <div className="flex flex-wrap items-center gap-3">
                        <MutedCaption>
                          {formatLastSynced(account.lastSyncedAt)}
                        </MutedCaption>
                        <MutedCaption className="inline-flex items-center gap-1">
                          <ShieldCheckIcon className="size-3 shrink-0" />
                          <span>
                            {formatCredentialBackend(account.credentialBackend)}
                          </span>
                        </MutedCaption>
                      </div>
                      {account.lastError ? (
                        <p className="text-ui-sm text-destructive">
                          {account.lastError}
                        </p>
                      ) : null}
                    </div>

                    <div className="flex shrink-0 flex-wrap items-center gap-2">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={loading || isSyncing}
                        onClick={() => void syncNow(account.id)}
                      >
                        <RefreshCwIcon
                          className={cn(
                            "size-3.5",
                            isSyncing && "animate-spin",
                          )}
                        />
                        Sync now
                      </Button>

                      {isConfirming ? (
                        <>
                          <Button
                            type="button"
                            variant="destructive"
                            size="sm"
                            disabled={loading}
                            onClick={() => {
                              setConfirmDisconnectId(null);
                              void disconnectAccount(account.id);
                            }}
                          >
                            Confirm disconnect
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => setConfirmDisconnectId(null)}
                          >
                            Cancel
                          </Button>
                        </>
                      ) : (
                        <Button
                          type="button"
                          variant="ghost"
                          size="sm"
                          disabled={loading}
                          onClick={() => setConfirmDisconnectId(account.id)}
                        >
                          <Trash2Icon className="size-3.5" />
                          Disconnect
                        </Button>
                      )}
                    </div>
                  </div>
                </SettingsDataRow>
              );
            })
          )}
        </SettingsGroupCard>
      </div>

      {!connectionOnly && <SettingsGroupCard>
        <SettingsRow
          settingId="accounts.sync-window"
          label="Sync history window"
          description={
            backfilling
              ? "Backfilling older conversations…"
              : "How far back to sync mail locally. Increasing this backfills older mail right away."
          }
          control={
            <Select
              value={String(effectiveSettings.syncDays)}
              onValueChange={(value) => {
                const days = Number(value);
                if (Number.isFinite(days)) {
                  void updateSyncSettings({ syncDays: days });
                }
              }}
            >
              <SelectTrigger
                aria-label="Sync history window"
                className="w-36"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SYNC_WINDOW_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
        <SettingsRow
          settingId="accounts.max-threads"
          label="Max synced threads"
          description="Maximum number of recent conversations cached locally per account."
          control={
            <Select
              value={String(effectiveSettings.maxBootstrapThreads)}
              onValueChange={(value) => {
                const maxThreads = Number(value);
                if (Number.isFinite(maxThreads)) {
                  void updateSyncSettings({ maxBootstrapThreads: maxThreads });
                }
              }}
            >
              <SelectTrigger
                aria-label="Max synced threads"
                className="w-36"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {MAX_THREADS_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
        <SettingsRow
          settingId="accounts.blob-cache"
          label="Attachment cache limit"
          description="Maximum local disk space for cached email attachments."
          control={
            <Select
              value={String(effectiveSettings.blobCacheMb)}
              onValueChange={(value) => {
                const mb = Number(value);
                if (Number.isFinite(mb)) {
                  void updateSyncSettings({ blobCacheMb: mb });
                }
              }}
            >
              <SelectTrigger
                aria-label="Attachment cache limit"
                className="w-36"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {BLOB_CACHE_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
      </SettingsGroupCard>}
    </div>
  );
}
