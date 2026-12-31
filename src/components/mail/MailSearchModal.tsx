import { useCallback, useEffect, useRef, useState } from "react";
import {
  Cloud,
  Paperclip,
  Search,
  Star,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  mailSearch,
  type EmailAddress,
  type MailSearchSort,
  type MailThreadSummary,
} from "../../lib/tauri";
import { useMail } from "../../store/mail";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";
import { SenderAvatar } from "./SenderAvatar";

const SEARCH_SORT_OPTIONS: readonly { value: MailSearchSort; label: string }[] =
  [
    { value: "newest", label: "Newest first" },
    { value: "oldest", label: "Oldest first" },
    { value: "relevance", label: "Relevance" },
  ];

export const OPEN_MAIL_SEARCH_EVENT = "fulcrum:open-mail-search";

export function openMailSearchModal(): void {
  window.dispatchEvent(new CustomEvent(OPEN_MAIL_SEARCH_EVENT));
}

interface SearchTip {
  syntax: string;
  description: string;
  insert: string;
}

const SEARCH_TIPS: readonly SearchTip[] = [
  { syntax: "from:", description: "From someone", insert: "from:" },
  { syntax: "subject:", description: "In the subject", insert: "subject:" },
  { syntax: "in:", description: "In a folder or label", insert: "in:" },
  {
    syntax: "has:attachment",
    description: "With attachments",
    insert: "has:attachment ",
  },
  { syntax: "is:unread", description: "Unread only", insert: "is:unread " },
  { syntax: "is:starred", description: "Starred only", insert: "is:starred " },
  {
    syntax: "after:",
    description: "On or after a date: 2026, 2026-03-15, March 2026",
    insert: "after:",
  },
  {
    syntax: "-word  a OR b",
    description: "Leave a word out, or find either",
    insert: "-",
  },
];

function formatSender(participants: EmailAddress[]): string {
  if (participants.length === 0) return "Unknown";
  return participants
    .slice(0, 2)
    .map((p) => p.name?.trim() || p.email)
    .join(", ");
}

function formatDate(timestampMs: number): string {
  const diffMs = Math.max(0, Date.now() - timestampMs);
  const mins = Math.floor(diffMs / 60_000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d`;
  return new Date(timestampMs).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

export default function MailSearchModal() {
  const activeAccountId = useMail((s) => s.activeAccountId);
  const selectThread = useMail((s) => s.selectThread);
  const runSearch = useMail((s) => s.runSearch);

  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [includeTrashAndSpam, setIncludeTrashAndSpam] = useState(false);
  const [remote, setRemote] = useState(false);
  const [sort, setSort] = useState<MailSearchSort>("newest");
  const [results, setResults] = useState<MailThreadSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedIndex, setSelectedIndex] = useState(0);

  const inputRef = useRef<HTMLInputElement>(null);
  const reqSeqRef = useRef(0);

  const closeModal = useCallback(() => {
    setOpen(false);
  }, []);

  useEffect(() => {
    const onOpen = () => {
      setOpen(true);
      setSelectedIndex(0);
    };
    window.addEventListener(OPEN_MAIL_SEARCH_EVENT, onOpen);
    return () => window.removeEventListener(OPEN_MAIL_SEARCH_EVENT, onOpen);
  }, []);

  useEffect(() => {
    if (!open) return;
    const id = requestAnimationFrame(() => inputRef.current?.focus());
    return () => cancelAnimationFrame(id);
  }, [open]);

  const executeSearch = useCallback(
    async (
      rawQuery: string,
      useRemote: boolean,
      withTrashAndSpam: boolean,
      searchSort: MailSearchSort,
    ) => {
      const trimmed = rawQuery.trim();
      if (!activeAccountId || !trimmed) {
        reqSeqRef.current += 1;
        setResults([]);
        setLoading(false);
        return;
      }
      const seq = ++reqSeqRef.current;
      setLoading(true);
      try {
        const hits = await mailSearch({
          accountId: activeAccountId,
          query: trimmed,
          mailboxId: null,
          remote: useRemote,
          includeTrashAndSpam: withTrashAndSpam,
          sort: searchSort,
          limit: 25,
        });
        if (reqSeqRef.current !== seq) return;
        setResults(hits);
        setSelectedIndex(0);
      } catch {
        if (reqSeqRef.current !== seq) return;
        setResults([]);
      } finally {
        if (reqSeqRef.current === seq) {
          setLoading(false);
        }
      }
    },
    [activeAccountId],
  );

  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    if (!trimmed) {
      reqSeqRef.current += 1;
      setResults([]);
      setLoading(false);
      setSelectedIndex(0);
      return;
    }
    const timer = window.setTimeout(() => {
      void executeSearch(trimmed, remote, includeTrashAndSpam, sort);
    }, 140);
    return () => window.clearTimeout(timer);
  }, [open, query, remote, includeTrashAndSpam, sort, executeSearch]);

  const insertTip = (tip: SearchTip) => {
    setQuery((prev) => {
      const base = prev.trimEnd();
      return base ? `${base} ${tip.insert}` : tip.insert;
    });
    inputRef.current?.focus();
  };

  const openThreadResult = (thread: MailThreadSummary) => {
    setOpen(false);
    void selectThread(thread.id);
  };

  if (!open) return null;

  const showingTips = query.trim().length === 0;
  const itemCount = showingTips ? SEARCH_TIPS.length : results.length;

  const handleKeyDown = (event: React.KeyboardEvent) => {
    const target = event.target instanceof HTMLElement ? event.target : null;
    if (
      target?.closest(
        '[role="combobox"], [role="listbox"], [role="option"], [data-slot="select-trigger"], [data-slot="select-content"]',
      )
    ) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      closeModal();
      return;
    }
    if (event.altKey && event.key.toLowerCase() === "t") {
      event.preventDefault();
      setIncludeTrashAndSpam((prev) => !prev);
      return;
    }
    if (event.key === "ArrowDown") {
      if (itemCount === 0) return;
      event.preventDefault();
      setSelectedIndex((prev) => (prev + 1) % itemCount);
      return;
    }
    if (event.key === "ArrowUp") {
      if (itemCount === 0) return;
      event.preventDefault();
      setSelectedIndex((prev) => (prev - 1 + itemCount) % itemCount);
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      if (showingTips) {
        const tip = SEARCH_TIPS[selectedIndex];
        if (tip) insertTip(tip);
        return;
      }
      if (event.shiftKey) {
        setOpen(false);
        void runSearch(query, remote, sort);
        return;
      }
      const chosen = results[selectedIndex];
      if (chosen) {
        openThreadResult(chosen);
      } else {
        void executeSearch(query, remote, includeTrashAndSpam, sort);
      }
    }
  };

  return (
    <div
      data-testid="mail-search-modal"
      role="dialog"
      aria-modal="true"
      aria-label="Search mail"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          closeModal();
        }
      }}
      onKeyDown={handleKeyDown}
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/45 px-4 pt-[11vh] backdrop-blur-[2px]"
    >
      <div className="flex w-full max-w-[640px] flex-col overflow-hidden rounded-[20px] border border-m3-outline-variant bg-popover shadow-2xl">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void executeSearch(query, remote, includeTrashAndSpam, sort);
          }}
          className="flex items-center gap-2 border-b border-m3-outline-variant/70 px-4 py-3"
        >
          <Search className="size-4 shrink-0 text-foreground-subtle" />
          <input
            ref={inputRef}
            data-testid="mail-search-input"
            aria-label="Search mail"
            placeholder="Search mail, people and subjects"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="min-w-0 flex-1 bg-transparent text-ui-md text-foreground outline-none placeholder:text-foreground-subtlest"
          />
          {query ? (
            <button
              type="button"
              aria-label="Clear search"
              onClick={() => {
                setQuery("");
                inputRef.current?.focus();
              }}
              className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-foreground-subtle hover:bg-surface-hover hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          ) : null}
          <button
            type="button"
            data-testid="mail-search-trash-spam"
            aria-pressed={includeTrashAndSpam}
            onClick={() => setIncludeTrashAndSpam((prev) => !prev)}
            className={cn(
              "inline-flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-ui-xs font-medium transition-colors",
              includeTrashAndSpam
                ? "border-primary/40 bg-m3-secondary-container text-m3-on-secondary-container"
                : "border-m3-outline-variant/80 text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
            )}
          >
            <Trash2 className="size-3.5 shrink-0" />
            <span>Trash and Spam</span>
          </button>
          <button
            type="button"
            aria-label="Search server"
            aria-pressed={remote}
            title={
              remote
                ? "Searching server (click for local only)"
                : "Include server search"
            }
            onClick={() => setRemote((prev) => !prev)}
            className={cn(
              "inline-flex h-7 shrink-0 cursor-pointer items-center gap-1 rounded-full border px-2 text-ui-xs font-medium transition-colors",
              remote
                ? "border-primary/40 bg-m3-secondary-container text-m3-on-secondary-container"
                : "border-m3-outline-variant/80 text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
            )}
          >
            <Cloud className="size-3.5 shrink-0" />
          </button>
        </form>

        <div className="max-h-[420px] overflow-y-auto px-2 py-2">
          {showingTips ? (
            <div className="flex flex-col gap-0.5">
              <MutedCaption className="px-3 pb-1.5 pt-1 text-[11px] font-semibold uppercase tracking-wider text-foreground-subtlest">
                Search tips
              </MutedCaption>
              {SEARCH_TIPS.map((tip, index) => {
                const active = index === selectedIndex;
                return (
                  <button
                    key={tip.syntax}
                    type="button"
                    onMouseEnter={() => setSelectedIndex(index)}
                    onClick={() => insertTip(tip)}
                    className={cn(
                      "flex w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2 text-left text-ui-sm transition-colors",
                      active
                        ? "bg-m3-secondary-container text-m3-on-secondary-container"
                        : "text-foreground hover:bg-surface-hover",
                    )}
                  >
                    <Zap className="size-3.5 shrink-0 text-foreground-subtle" />
                    <span className="shrink-0 font-mono text-ui-xs font-semibold">
                      {tip.syntax}
                    </span>
                    <span
                      className={cn(
                        "min-w-0 flex-1 truncate text-ui-xs",
                        active
                          ? "text-m3-on-secondary-container/85"
                          : "text-foreground-subtle",
                      )}
                    >
                      {tip.description}
                    </span>
                  </button>
                );
              })}
            </div>
          ) : loading && results.length === 0 ? (
            <div className="px-4 py-10 text-center">
              <MutedCaption as="p">Searching conversations…</MutedCaption>
            </div>
          ) : results.length === 0 ? (
            <div className="px-4 py-10 text-center">
              <MutedCaption as="p">No matching conversations.</MutedCaption>
            </div>
          ) : (
            <div className="flex flex-col gap-0.5">
              <div className="flex items-center justify-between gap-2 px-3 pb-1 pt-0.5">
                <MutedCaption className="text-[11px] font-semibold uppercase tracking-wider text-foreground-subtlest">
                  {results.length} result{results.length === 1 ? "" : "s"}
                </MutedCaption>
                <Select
                  value={sort}
                  onValueChange={(val) => setSort(val as MailSearchSort)}
                >
                  <SelectTrigger
                    aria-label="Sort search results"
                    data-testid="mail-search-sort"
                    className="h-7 w-auto gap-1.5 rounded-full border-m3-outline-variant/80 px-2.5 text-ui-xs"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {SEARCH_SORT_OPTIONS.map((opt) => (
                      <SelectItem key={opt.value} value={opt.value}>
                        {opt.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              {results.map((thread, index) => {
                const active = index === selectedIndex;
                const unread = thread.unreadCount > 0;
                const sender = thread.participants[0];
                return (
                  <button
                    key={thread.id}
                    type="button"
                    data-testid={`mail-search-result-${thread.id}`}
                    onMouseEnter={() => setSelectedIndex(index)}
                    onClick={() => openThreadResult(thread)}
                    className={cn(
                      "flex w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2 text-left transition-colors",
                      active
                        ? "bg-m3-secondary-container text-m3-on-secondary-container"
                        : "hover:bg-surface-hover",
                    )}
                  >
                    <SenderAvatar
                      name={sender?.name}
                      email={sender?.email}
                      unread={unread}
                    />
                    <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                      <div className="flex items-center gap-1.5">
                        <span
                          className={cn(
                            "min-w-0 flex-1 truncate text-ui-sm",
                            unread ? "font-semibold" : "font-medium",
                          )}
                        >
                          {formatSender(thread.participants)}
                        </span>
                        {thread.hasAttachments ? (
                          <Paperclip className="size-3 shrink-0 text-foreground-subtlest" />
                        ) : null}
                        {thread.isFlagged ? (
                          <Star className="size-3 shrink-0 fill-current text-warning" />
                        ) : null}
                        <MutedCaption className="m3-tabular shrink-0 text-[11px]">
                          {formatDate(thread.lastReceivedAt)}
                        </MutedCaption>
                      </div>
                      <span className="truncate text-ui-xs font-medium text-foreground">
                        {thread.subject || "(no subject)"}
                      </span>
                      <MutedCaption className="truncate text-[11px]">
                        {thread.snippet}
                      </MutedCaption>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <footer className="flex items-center justify-between gap-3 border-t border-m3-outline-variant/70 px-4 py-2 text-[11px] text-foreground-subtlest">
          <div className="flex flex-wrap items-center gap-3">
            <span className="inline-flex items-center gap-1">
              <kbd className="rounded border border-border/80 px-1 py-0.5 text-[10px]">
                ↑
              </kbd>
              <kbd className="rounded border border-border/80 px-1 py-0.5 text-[10px]">
                ↓
              </kbd>
              <span>Navigate</span>
            </span>
            <span className="inline-flex items-center gap-1">
              <kbd className="rounded border border-border/80 px-1.5 py-0.5 text-[10px]">
                Enter
              </kbd>
              <span>{showingTips ? "Insert" : "Open"}</span>
            </span>
            <span className="inline-flex items-center gap-1">
              <kbd className="rounded border border-border/80 px-1.5 py-0.5 text-[10px]">
                Alt+T
              </kbd>
              <span>Trash and Spam</span>
            </span>
            <span className="inline-flex items-center gap-1">
              <kbd className="rounded border border-border/80 px-1.5 py-0.5 text-[10px]">
                Esc
              </kbd>
              <span>Close</span>
            </span>
          </div>
        </footer>
      </div>
    </div>
  );
}
