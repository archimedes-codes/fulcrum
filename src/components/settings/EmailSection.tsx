import { useEffect, useMemo, useState, type FormEvent, type ReactElement } from "react";
import {
  KeyRoundIcon,
  MailIcon,
  RefreshCwIcon,
  ShieldCheckIcon,
  Trash2Icon,
  XIcon,
} from "lucide-react";

import type {
  AccountSyncStatus,
  MailAccount,
  MailPreviewAction,
  MailSettings,
} from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { useModelCatalog } from "@/store/modelCatalog";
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
import { Switch } from "@/components/ui/switch";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
  openSelectItems,
} from "./primitives";

const DEFAULT_SETTINGS: MailSettings = {
  undoSendSecs: 8,
  translationModel: null,
  syncDays: 90,
  maxBootstrapThreads: 500,
  blobCacheMb: 256,
  autoSuggestSpaces: false,
  notifyNewMail: true,
  markReadOnView: true,
  remoteImageAllowedDomains: [],
  previewActions: ["archive", "star", "markRead", "junk"],
  swipeRight: "archive",
  swipeLeft: "snooze",
  swipeLeftFull: "trash",
  swipeMouseEnabled: false,
  markReadMode: "immediately",
};

const PREVIEW_ACTION_OPTIONS: readonly {
  id: MailPreviewAction;
  label: string;
}[] = [
  { id: "archive", label: "Archive" },
  { id: "star", label: "Star" },
  { id: "markRead", label: "Mark read" },
  { id: "junk", label: "Junk" },
  { id: "trash", label: "Trash" },
];

const UNDO_SEND_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "0", label: "0s" },
  { value: "5", label: "5s" },
  { value: "8", label: "8s" },
  { value: "15", label: "15s" },
  { value: "30", label: "30s" },
];

const DEFAULT_TRANSLATION_MODEL = "__default__";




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

export default function EmailSection(): ReactElement {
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

  const catalogModels = useModelCatalog((s) => s.models);

  const [showTokenForm, setShowTokenForm] = useState(false);
  const [apiToken, setApiToken] = useState("");
  const [confirmDisconnectId, setConfirmDisconnectId] = useState<string | null>(
    null,
  );

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);
  // MERGE, do not substitute.
  //
  // `settings ?? DEFAULT_SETTINGS` was a substitution, so a settings object that
  // is PRESENT but PARTIAL — which is what the mail store holds before its first
  // fetch resolves, and what any fixture that sets only some fields produces —
  // reached the render with `undefined` in the fields it omitted, and
  // `previewActions.includes(...)` threw. Merging over the defaults makes every
  // field present, so a partial document degrades to its defaults instead of
  // crashing the Settings page.
  //
  // This was latent before, not introduced here: the original component had the
  // same line, and `email` never reached it because `SettingsPage`'s section
  // switch fell through to Updates. Wiring the section up is what exposed it.
  const effectiveSettings: MailSettings = {
    ...DEFAULT_SETTINGS,
    ...(settings ?? {}),
  };

  const undoSelect = useMemo(() => {
    const stored = String(effectiveSettings.undoSendSecs);
    const hasMatch = UNDO_SEND_OPTIONS.some((opt) => opt.value === stored);
    return {
      value: stored,
      items: hasMatch
        ? UNDO_SEND_OPTIONS
        : [...UNDO_SEND_OPTIONS, { value: stored, label: `${stored}s` }],
    };
  }, [effectiveSettings.undoSendSecs]);

  const translationModelSelect = useMemo(() => {
    const seen = new Set<string>();
    const options: { value: string; label: string }[] = [
      { value: DEFAULT_TRANSLATION_MODEL, label: "Default session model" },
    ];
    for (const model of catalogModels) {
      const key = `${model.provider}/${model.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      options.push({ value: key, label: key });
    }
    return openSelectItems(
      effectiveSettings.translationModel ?? DEFAULT_TRANSLATION_MODEL,
      options,
    );
  }, [catalogModels, effectiveSettings.translationModel]);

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

  const handleUndoSendChange = (val: string) => {
    const secs = Number(val);
    if (!Number.isFinite(secs)) return;
    void saveSettings({
      ...effectiveSettings,
      undoSendSecs: secs,
    });
  };

  const handleTranslationModelChange = (val: string) => {
    void saveSettings({
      ...effectiveSettings,
      translationModel: val === DEFAULT_TRANSLATION_MODEL ? null : val,
    });
  };

  const handleToggleNotifyNewMail = (checked: boolean) => {
    void saveSettings({
      ...effectiveSettings,
      notifyNewMail: checked,
    });
  };

  const handleToggleMarkReadOnView = (checked: boolean) => {
    void saveSettings({
      ...effectiveSettings,
      markReadOnView: checked,
    });
  };

  const handleToggleAutoSuggestSpaces = (checked: boolean) => {
    void saveSettings({
      ...effectiveSettings,
      autoSuggestSpaces: checked,
    });
  };

  const handleTogglePreviewAction = (action: MailPreviewAction) => {
    const current = new Set(effectiveSettings.previewActions);
    if (current.has(action)) current.delete(action);
    else current.add(action);
    const ordered = PREVIEW_ACTION_OPTIONS.map((o) => o.id).filter((id) =>
      current.has(id),
    );
    void saveSettings({
      ...effectiveSettings,
      previewActions: ordered,
    });
  };

  const handleRemoveAllowedDomain = (domain: string) => {
    void saveSettings({
      ...effectiveSettings,
      remoteImageAllowedDomains: effectiveSettings.remoteImageAllowedDomains.filter(
        (d) => d !== domain,
      ),
    });
  };

  const bootstrapSummary = `${effectiveSettings.syncDays} days / ${effectiveSettings.maxBootstrapThreads} threads · ${effectiveSettings.blobCacheMb} MB attachment cache`;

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

      <SettingsGroupCard>
        <div className="border-b border-border px-4 py-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0">
              <div className="text-ui-base font-medium text-foreground">
                Accounts
              </div>
              <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
                Connect Fastmail accounts with OAuth2 or an API Token fallback.
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                type="button"
                size="sm"
                disabled={loading}
                onClick={() => void connectFastmailOAuth()}
              >
                <MailIcon className="size-3.5" />
                Connect Fastmail (OAuth)
              </Button>
              <Button
                type="button"
                variant="outline"
                size="sm"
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

        {accounts.length === 0 ? (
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

      <SettingsGroupCard>
        <div className="border-b border-border px-4 py-3">
          <div className="text-ui-base font-medium text-foreground">
            Preferences
          </div>
          <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
            Configure send safety, translation model, and local mailbox cache
            limits.
          </div>
        </div>

        <SettingsRow
          label="Undo Send delay"
          description="How long outgoing emails stay queued locally before dispatch so you can cancel accidental sends."
          control={
            <Select
              value={undoSelect.value}
              onValueChange={handleUndoSendChange}
            >
              <SelectTrigger aria-label="Undo Send delay" className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {undoSelect.items.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />

        <SettingsRow
          label="Translation model"
          description="Optional separate model for translating email messages (uses the default session model when unset)."
          controlLayout="wide"
          control={
            <div className="flex w-full items-center justify-end">
              <Select
                value={translationModelSelect.value}
                onValueChange={handleTranslationModelChange}
              >
                <SelectTrigger
                  aria-label="Translation model"
                  className="w-48 sm:w-64"
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {translationModelSelect.items.map((opt) => (
                    <SelectItem key={opt.value} value={opt.value}>
                      {opt.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          }
        />

        <SettingsRow
          label="New mail notifications"
          description="Show a desktop notification when new unread emails arrive in your Inbox."
          control={
            <Switch
              aria-label="New mail notifications"
              checked={effectiveSettings.notifyNewMail}
              onCheckedChange={handleToggleNotifyNewMail}
            />
          }
        />

        <SettingsRow
          label="Mark as read when viewed"
          description="Automatically mark an unread conversation as read when you open it."
          control={
            <Switch
              aria-label="Mark as read when viewed"
              checked={effectiveSettings.markReadOnView}
              onCheckedChange={handleToggleMarkReadOnView}
            />
          }
        />

        <SettingsRow
          label="Auto-suggest Spaces"
          description="Automatically guess Space links using heuristics during sync. Explicit Space rules always run."
          control={
            <Switch
              aria-label="Auto-suggest Spaces"
              checked={effectiveSettings.autoSuggestSpaces}
              onCheckedChange={handleToggleAutoSuggestSpaces}
            />
          }
        />

        <SettingsRow
          label="Thread list quick actions"
          description="Choose which action icons appear on the right side of each conversation preview."
          controlLayout="wide"
          control={
            <div className="flex flex-wrap items-center justify-end gap-1.5">
              {PREVIEW_ACTION_OPTIONS.map((opt) => {
                const enabled = effectiveSettings.previewActions.includes(opt.id);
                return (
                  <Button
                    key={opt.id}
                    type="button"
                    variant={enabled ? "secondary" : "outline"}
                    size="xs"
                    aria-pressed={enabled}
                    onClick={() => handleTogglePreviewAction(opt.id)}
                  >
                    {opt.label}
                  </Button>
                );
              })}
            </div>
          }
        />

        <SettingsRow
          label="Allowed remote-image domains"
          description="Sender domains remembered when you click Load remote images."
          controlLayout="wide"
          control={
            effectiveSettings.remoteImageAllowedDomains.length === 0 ? (
              <MutedCaption className="text-right">None yet</MutedCaption>
            ) : (
              <div className="flex flex-wrap items-center justify-end gap-1.5">
                {effectiveSettings.remoteImageAllowedDomains.map((domain) => (
                  <span
                    key={domain}
                    className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-ui-xs text-foreground"
                  >
                    <span>{domain}</span>
                    <button
                      type="button"
                      aria-label={`Remove allowed domain ${domain}`}
                      onClick={() => handleRemoveAllowedDomain(domain)}
                      className="text-foreground-subtle hover:text-foreground"
                    >
                      <XIcon className="size-3" />
                    </button>
                  </span>
                ))}
              </div>
            )
          }
        />

        <SettingsRow
          label="Bootstrap sync window"
          description="Initial history window and local attachment blob cache budget."
          controlLayout="wide"
          control={
            <MutedCaption className="text-right">
              {bootstrapSummary}
            </MutedCaption>
          }
        />
      </SettingsGroupCard>
    </div>
  );
}
