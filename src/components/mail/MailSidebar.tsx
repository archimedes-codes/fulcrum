import { useEffect, useState, type ReactNode } from "react";
import {
  Archive,
  Bell,
  Calendar,
  CalendarClock,
  Clock,
  Cloud,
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
  X,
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
  const mailboxes = useMail((s) => s.mailboxes);
  const activeMailboxId = useMail((s) => s.activeMailboxId);
  const smartFilter = useMail((s) => s.smartFilter);
  const searchQuery = useMail((s) => s.searchQuery);
  const searchResults = useMail((s) => s.searchResults);
  const selectAccount = useMail((s) => s.selectAccount);
  const selectMailbox = useMail((s) => s.selectMailbox);
  const setSmartFilter = useMail((s) => s.setSmartFilter);
  const runSearch = useMail((s) => s.runSearch);
  const openComposer = useMail((s) => s.openComposer);
  const syncNow = useMail((s) => s.syncNow);
  const snoozes = useMailSnooze((s) => s.snoozes);
  const snoozedViewActive = useMailSnooze((s) => s.snoozedViewActive);
  const loadSnoozes = useMailSnooze((s) => s.loadSnoozes);
  const setSnoozedViewActive = useMailSnooze((s) => s.setSnoozedViewActive);

  const [inputValue, setInputValue] = useState(searchQuery);
  const [remoteSearch, setRemoteSearch] = useState(false);

  useEffect(() => {
    setInputValue(searchQuery);
  }, [searchQuery]);

  useEffect(() => {
    setSnoozedViewActive(false);
    if (!activeAccountId) {
      useMailSnooze.setState({ snoozes: [] });
      return;
    }
    void loadSnoozes(activeAccountId);
  }, [activeAccountId, loadSnoozes, setSnoozedViewActive]);

  const { systemMailboxes, labelMailboxes } = partitionMailboxes(mailboxes);
  const inboxIndex = systemMailboxes.findIndex(
    (mb) => mb.role?.toLowerCase() === "inbox",
  );
  const snoozeInsertAfter = inboxIndex >= 0 ? inboxIndex : -1;

  const handleSearchSubmit = (event: React.FormEvent) => {
    event.preventDefault();
    void runSearch(inputValue, remoteSearch);
  };

  const handleToggleRemote = () => {
    const next = !remoteSearch;
    setRemoteSearch(next);
    if (inputValue.trim()) {
      void runSearch(inputValue, next);
    }
  };

  const handleClearSearch = () => {
    setInputValue("");
    void runSearch("", remoteSearch);
  };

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
      {/* M3 Expressive Contained Search Bar moved into the sidebar so the
          thread list keeps maximum vertical room for conversations. */}
      <form onSubmit={handleSearchSubmit} className="px-0.5 pt-0.5">
        <div className="relative flex h-9 items-center rounded-full bg-m3-surface-high px-3 transition-[box-shadow,background-color] duration-150 focus-within:ring-2 focus-within:ring-primary/35">
          <Search className="pointer-events-none mr-2 size-4 shrink-0 text-foreground-subtle" />
          <input
            data-testid="mail-search-input"
            aria-label="Search mail"
            placeholder="Search mail"
            value={inputValue}
            onChange={(e) => {
              const next = e.target.value;
              setInputValue(next);
              if (!next.trim() && searchResults !== null) {
                void runSearch("", remoteSearch);
              }
            }}
            className="w-full min-w-0 bg-transparent text-ui-sm text-foreground outline-none placeholder:text-foreground-subtlest"
          />
          {inputValue ? (
            <button
              type="button"
              aria-label="Clear search"
              onClick={handleClearSearch}
              className="ml-1 flex size-5 shrink-0 cursor-pointer items-center justify-center rounded-full text-foreground-subtle hover:bg-surface-hover hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          ) : (
            <kbd className="pointer-events-none ml-1 shrink-0 rounded border border-border/70 px-1.5 py-0.5 text-[10px] font-medium leading-none text-foreground-subtlest">
              /
            </kbd>
          )}
          <button
            type="button"
            aria-label="Search server"
            aria-pressed={remoteSearch}
            title={
              remoteSearch
                ? "Searching server (click for local search)"
                : "Search server"
            }
            onClick={handleToggleRemote}
            className={cn(
              "ml-1 flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors",
              remoteSearch
                ? "bg-m3-secondary-container text-m3-on-secondary-container"
                : "text-foreground-subtlest hover:bg-surface-hover hover:text-foreground",
            )}
          >
            <Cloud className="size-3.5" />
          </button>
        </div>
      </form>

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
          aria-label="Sync now"
          title="Sync now"
          disabled={!activeAccountId}
          onClick={() => void syncNow()}
          className="size-11 shrink-0 rounded-full bg-surface/65 px-0 text-foreground-subtle hover:bg-surface-hover hover:text-foreground"
        >
          <RefreshCw className="size-4" />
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
