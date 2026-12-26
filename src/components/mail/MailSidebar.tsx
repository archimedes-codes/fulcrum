import { useEffect, useState, type ReactNode } from "react";
import {
  Archive,
  Bell,
  Calendar,
  CalendarClock,
  Clock,
  FileEdit,
  Inbox,
  Mail,
  Newspaper,
  PenSquare,
  RefreshCw,
  Search,
  Send,
  Settings,
  ShieldAlert,
  Tag,
  Trash2,
  Users,
} from "lucide-react";
import type { Mailbox } from "../../lib/tauri";
import { useAppMode } from "../../store/appMode";
import { useMail, type MailSmartFilter } from "../../store/mail";
import { useMailSnooze } from "../../store/mailSnooze";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";
import { openMailSearchModal } from "./MailSearchModal";

interface SmartFilterItem {
  id: Exclude<MailSmartFilter, "all">;
  label: string;
  icon: ReactNode;
}

const SMART_FILTERS: readonly SmartFilterItem[] = [
  { id: "people", label: "People", icon: <Users className="size-4 shrink-0" /> },
  {
    id: "notifications",
    label: "Notifications",
    icon: <Bell className="size-4 shrink-0" />,
  },
  {
    id: "newsletters",
    label: "Newsletters",
    icon: <Newspaper className="size-4 shrink-0" />,
  },
  {
    id: "invitations",
    label: "Invitations",
    icon: <Calendar className="size-4 shrink-0" />,
  },
];

const ROLE_ORDER: Record<string, number> = {
  inbox: 0,
  drafts: 1,
  sent: 2,
  scheduled: 3,
  archive: 4,
  junk: 5,
  spam: 5,
  trash: 6,
};

const LABEL_COLORS = [
  "text-violet-400",
  "text-rose-400",
  "text-amber-400",
  "text-teal-400",
  "text-emerald-400",
  "text-sky-400",
] as const;

function isSystemMailbox(mb: Mailbox): boolean {
  const role = mb.role?.toLowerCase();
  return role !== undefined && role in ROLE_ORDER;
}

function labelColorClass(name: string): string {
  let hash = 0;
  for (let i = 0; i < name.length; i += 1) {
    hash = (hash * 31 + name.charCodeAt(i)) >>> 0;
  }
  return LABEL_COLORS[hash % LABEL_COLORS.length]!;
}

function mailboxIcon(role: string | null): ReactNode {
  switch (role?.toLowerCase()) {
    case "inbox":
      return <Inbox className="size-4 shrink-0" />;
    case "sent":
      return <Send className="size-4 shrink-0" />;
    case "drafts":
      return <FileEdit className="size-4 shrink-0" />;
    case "scheduled":
      return <CalendarClock className="size-4 shrink-0" />;
    case "archive":
      return <Archive className="size-4 shrink-0" />;
    case "junk":
    case "spam":
      return <ShieldAlert className="size-4 shrink-0" />;
    case "trash":
      return <Trash2 className="size-4 shrink-0" />;
    default:
      return <Tag className="size-4 shrink-0" />;
  }
}

function partitionMailboxes(mailboxes: Mailbox[]): {
  systemMailboxes: Mailbox[];
  labelMailboxes: Mailbox[];
} {
  const systemMailboxes: Mailbox[] = [];
  const labelMailboxes: Mailbox[] = [];
  for (const mb of mailboxes) {
    if (isSystemMailbox(mb)) {
      systemMailboxes.push(mb);
    } else {
      labelMailboxes.push(mb);
    }
  }
  systemMailboxes.sort((a, b) => {
    const ra = ROLE_ORDER[a.role!.toLowerCase()] ?? 50;
    const rb = ROLE_ORDER[b.role!.toLowerCase()] ?? 50;
    if (ra !== rb) return ra - rb;
    if (a.sortOrder !== b.sortOrder) return a.sortOrder - b.sortOrder;
    return a.name.localeCompare(b.name);
  });
  labelMailboxes.sort((a, b) => {
    if (a.sortOrder !== b.sortOrder) return a.sortOrder - b.sortOrder;
    return a.name.localeCompare(b.name);
  });
  return { systemMailboxes, labelMailboxes };
}

// M3 Expressive Expanded Navigation Rail items: CornerFull pill active indicator
// backed by `secondary container` / `on secondary container` and emphasized label.
const ROW_BASE =
  "m3-morph-pill flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-full px-3.5 text-left text-ui-sm";
const ROW_ACTIVE =
  "bg-m3-secondary-container font-semibold text-m3-on-secondary-container [&_svg]:stroke-[2.25]";
const ROW_IDLE =
  "font-medium text-foreground-subtle hover:bg-surface-hover hover:text-foreground";

export default function MailSidebar() {
  const accounts = useMail((s) => s.accounts);
  const activeAccountId = useMail((s) => s.activeAccountId);
  const mailError = useMail((s) => s.error);
  const mailboxes = useMail((s) => s.mailboxes);
  const activeMailboxId = useMail((s) => s.activeMailboxId);
  const smartFilter = useMail((s) => s.smartFilter);
  const selectAccount = useMail((s) => s.selectAccount);
  const selectMailbox = useMail((s) => s.selectMailbox);
  const setSmartFilter = useMail((s) => s.setSmartFilter);
  const openComposer = useMail((s) => s.openComposer);
  const syncNow = useMail((s) => s.syncNow);
  const snoozes = useMailSnooze((s) => s.snoozes);
  const snoozedViewActive = useMailSnooze((s) => s.snoozedViewActive);
  const loadSnoozes = useMailSnooze((s) => s.loadSnoozes);
  const setSnoozedViewActive = useMailSnooze((s) => s.setSnoozedViewActive);
  const [manualSyncing, setManualSyncing] = useState(false);

  useEffect(() => {
    setSnoozedViewActive(false);
    if (!activeAccountId) {
      useMailSnooze.setState({ snoozes: [] });
      return;
    }
    void loadSnoozes(activeAccountId);
  }, [activeAccountId, loadSnoozes, setSnoozedViewActive]);

  const activeAccount =
    accounts.find((acc) => acc.id === activeAccountId) ?? null;
  const isSyncing = manualSyncing || activeAccount?.status === "syncing";
  const syncError =
    mailError ??
    (activeAccount &&
    (activeAccount.status === "error" ||
      activeAccount.status === "authRequired" ||
      activeAccount.status === "tempLocked")
      ? (activeAccount.lastError ?? "Sync failed")
      : null);

  const handleSyncClick = async () => {
    if (!activeAccountId || manualSyncing) return;
    setManualSyncing(true);
    try {
      await syncNow();
    } finally {
      setManualSyncing(false);
    }
  };

  const { systemMailboxes, labelMailboxes } = partitionMailboxes(mailboxes);
  const inboxIndex = systemMailboxes.findIndex(
    (mb) => mb.role?.toLowerCase() === "inbox",
  );
  const snoozeInsertAfter = inboxIndex >= 0 ? inboxIndex : -1;

  if (accounts.length === 0) {
    return (
      <div
        data-testid="mail-sidebar"
        className="flex min-h-0 flex-1 flex-col justify-center gap-3 px-3 py-4"
      >
        <div className="flex flex-col gap-1.5 rounded-lg border border-border bg-surface p-3">
          <div className="flex items-center gap-2 text-ui-sm font-medium text-foreground">
            <Mail className="size-4 shrink-0 text-foreground-subtle" />
            <span>No email connected</span>
          </div>
          <MutedCaption as="p">
            Connect a Fastmail account to sync your inbox, read threads, and draft replies.
          </MutedCaption>
          <Button
            type="button"
            variant="default"
            size="sm"
            className="mt-1 w-full bg-primary text-primary-foreground"
            onClick={() => useAppMode.getState().requestSettingsSection("email")}
          >
            <Settings className="size-3.5" />
            Open Email Settings
          </Button>
        </div>
      </div>
    );
  }

  const snoozedButton = (
    <button
      key="snoozed"
      type="button"
      data-testid="mail-sidebar-snoozed"
      aria-pressed={snoozedViewActive}
      onClick={() => setSnoozedViewActive(true)}
      className={cn(ROW_BASE, snoozedViewActive ? ROW_ACTIVE : ROW_IDLE)}
    >
      <Clock className="size-4 shrink-0" />
      <span className="min-w-0 flex-1 truncate">Snoozed</span>
      {snoozes.length > 0 ? (
        <span
          data-testid="mail-sidebar-snoozed-count"
          className={cn(
            "m3-tabular shrink-0 rounded-full px-2 py-0.5 text-[11px] font-bold leading-4",
            snoozedViewActive
              ? "bg-primary/15 text-m3-on-secondary-container"
              : "text-foreground-subtle",
          )}
        >
          {snoozes.length}
        </span>
      ) : null}
    </button>
  );

  return (
    <div
      data-testid="mail-sidebar"
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2.5 py-2"
    >
      {/* Search palette trigger — clicking or pressing `/` opens MailSearchModal. */}
      <div className="px-0.5 pt-0.5">
        <button
          type="button"
          data-testid="mail-search-trigger"
          aria-label="Search mail"
          onClick={openMailSearchModal}
          className="flex h-9 w-full cursor-pointer items-center rounded-full bg-m3-surface-high px-3 text-left text-ui-sm text-foreground-subtlest transition-colors hover:bg-surface-hover hover:text-foreground"
        >
          <Search className="mr-2 size-4 shrink-0 text-foreground-subtle" />
          <span className="min-w-0 flex-1 truncate">Search mail</span>
          <kbd className="ml-1 shrink-0 rounded border border-border/70 px-1.5 py-0.5 text-[10px] font-medium leading-none text-foreground-subtlest">
            /
          </kbd>
        </button>
      </div>

      {/* COMPOSE, AND THE SYNC BESIDE IT.
          Both arrived here from the chrome bar. Compose keeps its primary weight
          because writing is the action the button is for; Sync is a ghost so the
          pair reads as one action and its refresh rather than as two competing
          calls to attention.

          Sync's disabled rule is the same one the chrome bar used — no active
          account means nothing to sync — and it is `activeMailAccountId` rather
          than a count, because syncing an account that is not selected is not
          what this button promises. */}
      <div className="flex items-center gap-2 px-0.5">
        <Button
          type="button"
          variant="default"
          size="lg"
          className="m3-morph-fab h-11 min-w-0 flex-1 justify-center gap-2 rounded-[16px] bg-m3-primary-container px-4 text-m3-on-primary-container shadow-none hover:bg-m3-primary-container hover:brightness-105 hover:shadow-xs m3-label-large-emph"
          onClick={() => openComposer()}
        >
          <PenSquare className="size-4" />
          Compose
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="lg"
          data-testid="mail-sync-button"
          data-sync-state={isSyncing ? "syncing" : syncError ? "error" : "idle"}
          aria-label="Sync now"
          aria-busy={isSyncing}
          title={
            isSyncing
              ? "Syncing…"
              : syncError
                ? `Sync error: ${syncError} — click to retry`
                : "Sync now"
          }
          disabled={!activeAccountId}
          onClick={() => void handleSyncClick()}
          className={cn(
            "relative size-11 shrink-0 rounded-full px-0 transition-colors",
            isSyncing
              ? "bg-m3-secondary-container/70 text-m3-on-secondary-container"
              : syncError
                ? "bg-destructive/15 text-destructive ring-1 ring-destructive/40 hover:bg-destructive/25 hover:text-destructive"
                : "bg-surface/65 text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
          )}
        >
          <RefreshCw className={cn("size-4", isSyncing && "animate-spin")} />
        </Button>
      </div>

      {accounts.length > 1 ? (
        <div className="flex flex-col gap-1">
          <MutedCaption className="px-1 uppercase tracking-wide">
            Account
          </MutedCaption>
          <Select
            value={activeAccountId ?? undefined}
            onValueChange={(id) => void selectAccount(id)}
          >
            <SelectTrigger className="w-full" aria-label="Mail account">
              <SelectValue placeholder="Select account" />
            </SelectTrigger>
            <SelectContent>
              {accounts.map((acc) => (
                <SelectItem key={acc.id} value={acc.id}>
                  {acc.displayName ? `${acc.displayName} (${acc.email})` : acc.email}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      ) : null}

      <nav aria-label="Smart inbox" className="flex flex-col gap-0.5">
        <MutedCaption className="px-3.5 pb-1 m3-label-medium text-foreground-subtlest">
          Smart Inbox
        </MutedCaption>
        {SMART_FILTERS.map((item) => {
          const active = !snoozedViewActive && smartFilter === item.id;
          return (
            <button
              key={item.id}
              type="button"
              aria-pressed={active}
              onClick={() => {
                setSnoozedViewActive(false);
                void setSmartFilter(active ? "all" : item.id);
              }}
              className={cn(ROW_BASE, active ? ROW_ACTIVE : ROW_IDLE)}
            >
              {item.icon}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
            </button>
          );
        })}
      </nav>

      <nav aria-label="Mailboxes" className="flex flex-col gap-0.5">
        <MutedCaption className="px-3.5 pb-1 m3-label-medium text-foreground-subtlest">
          Mailboxes
        </MutedCaption>
        {snoozeInsertAfter === -1 ? snoozedButton : null}
        {systemMailboxes.map((mb, idx) => {
          const active = !snoozedViewActive && activeMailboxId === mb.id;
          const unread = mb.unreadThreads || mb.unreadEmails;
          const isInbox = mb.role?.toLowerCase() === "inbox";
          return (
            <div key={mb.id} className="flex flex-col gap-0.5">
              <button
                type="button"
                aria-pressed={active}
                onClick={() => {
                  setSnoozedViewActive(false);
                  void selectMailbox(mb.id);
                }}
                className={cn(ROW_BASE, active ? ROW_ACTIVE : ROW_IDLE)}
              >
                {mailboxIcon(mb.role)}
                <span className="min-w-0 flex-1 truncate">{mb.name}</span>
                {unread > 0 ? (
                  <span
                    className={cn(
                      "m3-tabular shrink-0 rounded-full px-2 py-0.5 text-[11px] font-bold leading-4",
                      active
                        ? "bg-primary/15 text-m3-on-secondary-container"
                        : isInbox
                          ? "bg-m3-primary-container text-m3-on-primary-container"
                          : "text-foreground-subtle",
                    )}
                  >
                    {unread}
                  </span>
                ) : null}
              </button>
              {idx === snoozeInsertAfter ? snoozedButton : null}
            </div>
          );
        })}
      </nav>

      {labelMailboxes.length > 0 ? (
        <nav aria-label="Labels" className="flex flex-col gap-0.5">
          <MutedCaption className="px-3.5 pb-1 m3-label-medium text-foreground-subtlest">
            Labels
          </MutedCaption>
          {labelMailboxes.map((mb) => {
            const active = !snoozedViewActive && activeMailboxId === mb.id;
            const unread = mb.unreadThreads || mb.unreadEmails;
            return (
              <button
                key={mb.id}
                type="button"
                aria-pressed={active}
                onClick={() => {
                  setSnoozedViewActive(false);
                  void selectMailbox(mb.id);
                }}
                className={cn(ROW_BASE, active ? ROW_ACTIVE : ROW_IDLE)}
              >
                <Tag className={cn("size-4 shrink-0", labelColorClass(mb.name))} />
                <span className="min-w-0 flex-1 truncate">{mb.name}</span>
                {unread > 0 ? (
                  <span
                    className={cn(
                      "m3-tabular shrink-0 rounded-full px-2 py-0.5 text-[11px] font-bold leading-4",
                      active
                        ? "bg-primary/15 text-m3-on-secondary-container"
                        : "text-foreground-subtle",
                    )}
                  >
                    {unread}
                  </span>
                ) : null}
              </button>
            );
          })}
        </nav>
      ) : null}
    </div>
  );
}
