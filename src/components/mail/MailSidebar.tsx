import {
  Archive,
  Bell,
  Calendar,
  FileEdit,
  Folder,
  Inbox,
  Mail,
  Newspaper,
  PenSquare,
  RefreshCw,
  Send,
  Settings,
  ShieldAlert,
  Trash2,
  Users,
} from "lucide-react";
import type { ReactNode } from "react";
import type { Mailbox } from "../../lib/tauri";
import { useAppMode } from "../../store/appMode";
import { useMail, type MailSmartFilter } from "../../store/mail";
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
  id: MailSmartFilter;
  label: string;
  icon: ReactNode;
}

const SMART_FILTERS: readonly SmartFilterItem[] = [
  { id: "people", label: "People", icon: <Users className="size-3.5 shrink-0" /> },
  {
    id: "notifications",
    label: "Notifications",
    icon: <Bell className="size-3.5 shrink-0" />,
  },
  {
    id: "newsletters",
    label: "Newsletters",
    icon: <Newspaper className="size-3.5 shrink-0" />,
  },
  {
    id: "invitations",
    label: "Invitations",
    icon: <Calendar className="size-3.5 shrink-0" />,
  },
  { id: "all", label: "All Mail", icon: <Mail className="size-3.5 shrink-0" /> },
];

const ROLE_ORDER: Record<string, number> = {
  inbox: 0,
  sent: 1,
  drafts: 2,
  archive: 3,
  junk: 4,
  trash: 5,
};

function mailboxIcon(role: string | null): ReactNode {
  switch (role?.toLowerCase()) {
    case "inbox":
      return <Inbox className="size-3.5 shrink-0" />;
    case "sent":
      return <Send className="size-3.5 shrink-0" />;
    case "drafts":
      return <FileEdit className="size-3.5 shrink-0" />;
    case "archive":
      return <Archive className="size-3.5 shrink-0" />;
    case "junk":
    case "spam":
      return <ShieldAlert className="size-3.5 shrink-0" />;
    case "trash":
      return <Trash2 className="size-3.5 shrink-0" />;
    default:
      return <Folder className="size-3.5 shrink-0" />;
  }
}

function sortMailboxes(mailboxes: Mailbox[]): Mailbox[] {
  return mailboxes.slice().sort((a, b) => {
    const ra = a.role ? (ROLE_ORDER[a.role.toLowerCase()] ?? 50) : 50;
    const rb = b.role ? (ROLE_ORDER[b.role.toLowerCase()] ?? 50) : 50;
    if (ra !== rb) return ra - rb;
    if (a.sortOrder !== b.sortOrder) return a.sortOrder - b.sortOrder;
    return a.name.localeCompare(b.name);
  });
}

const ROW_BASE =
  "flex h-7 w-full items-center gap-2 rounded-md px-2 text-left text-ui-sm transition-colors";
const ROW_ACTIVE = "bg-selected font-medium text-foreground";
const ROW_IDLE =
  "text-foreground-subtle hover:bg-surface-hover hover:text-foreground";

export default function MailSidebar() {
  const accounts = useMail((s) => s.accounts);
  const activeAccountId = useMail((s) => s.activeAccountId);
  const mailboxes = useMail((s) => s.mailboxes);
  const activeMailboxId = useMail((s) => s.activeMailboxId);
  const smartFilter = useMail((s) => s.smartFilter);
  const selectAccount = useMail((s) => s.selectAccount);
  const selectMailbox = useMail((s) => s.selectMailbox);
  const setSmartFilter = useMail((s) => s.setSmartFilter);
  const openComposer = useMail((s) => s.openComposer);
  const syncNow = useMail((s) => s.syncNow);

  const sortedMailboxes = sortMailboxes(mailboxes);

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

  return (
    <div
      data-testid="mail-sidebar"
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2.5 py-2"
    >
      {/* COMPOSE, AND THE SYNC BESIDE IT.
          Both arrived here from the chrome bar. Compose keeps its primary weight
          because writing is the action the button is for; Sync is a ghost so the
          pair reads as one action and its refresh rather than as two competing
          calls to attention.

          Sync's disabled rule is the same one the chrome bar used — no active
          account means nothing to sync — and it is `activeMailAccountId` rather
          than a count, because syncing an account that is not selected is not
          what this button promises. */}
      <div className="flex items-center gap-1.5">
        <Button
          type="button"
          variant="default"
          size="lg"
          className="min-w-0 flex-1 justify-center bg-primary text-primary-foreground"
          onClick={() => openComposer()}
        >
          <PenSquare className="size-3.5" />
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
          className="size-10 shrink-0 px-0"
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
        <MutedCaption className="px-2 pb-1 uppercase tracking-wide">
          Smart Inbox
        </MutedCaption>
        {SMART_FILTERS.map((item) => {
          const active = smartFilter === item.id;
          return (
            <button
              key={item.id}
              type="button"
              aria-pressed={active}
              onClick={() => void setSmartFilter(item.id)}
              className={cn(ROW_BASE, active ? ROW_ACTIVE : ROW_IDLE)}
            >
              {item.icon}
              <span className="min-w-0 flex-1 truncate">{item.label}</span>
            </button>
          );
        })}
      </nav>

      <nav aria-label="Mailboxes" className="flex flex-col gap-0.5">
        <MutedCaption className="px-2 pb-1 uppercase tracking-wide">
          Mailboxes
        </MutedCaption>
        {sortedMailboxes.map((mb) => {
          const active = activeMailboxId === mb.id;
          const unread = mb.unreadThreads || mb.unreadEmails;
          return (
            <button
              key={mb.id}
              type="button"
              aria-pressed={active}
              onClick={() => void selectMailbox(mb.id)}
              className={cn(ROW_BASE, active ? ROW_ACTIVE : ROW_IDLE)}
            >
              {mailboxIcon(mb.role)}
              <span className="min-w-0 flex-1 truncate">{mb.name}</span>
              {unread > 0 ? (
                <MutedCaption className="shrink-0 font-medium">
                  {unread}
                </MutedCaption>
              ) : null}
            </button>
          );
        })}
      </nav>
    </div>
  );
}
