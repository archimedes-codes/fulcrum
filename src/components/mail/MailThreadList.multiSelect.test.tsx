import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { MailThreadSummary } from "../../lib/tauri";
import { useMail } from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { resetStores } from "../../test/resetStores";
import MailThreadList from "./MailThreadList";

vi.mock("../../store/mailBulk", () => ({ mutateThreads: vi.fn().mockResolvedValue({ succeeded: 2, failed: 0 }) }));
import { mutateThreads } from "../../store/mailBulk";

function thread(id: string): MailThreadSummary {
  return {
    id, accountId: "acc_1", subject: `Conversation ${id}`, snippet: `Snippet ${id}`,
    participants: [{ name: `Sender ${id}`, email: `${id}@example.com` }],
    lastReceivedAt: 1_700_000_000_000, messageCount: 1, unreadCount: 0, isFlagged: false,
    hasAttachments: false, smartCategory: "people", mailboxIds: ["mb_inbox"], spaceLinks: [],
  };
}

function renderThreads(initial: Partial<ReturnType<typeof useMail.getState>> = {}) {
  const selectThread = vi.fn().mockResolvedValue(undefined);
  useMail.setState({
    accounts: [{ id: "acc_1", provider: "fastmailJmap", authKind: "oauth", email: "alice@example.com", displayName: "Alice", jmapAccountId: "u1", status: "idle", lastError: null, lastSyncedAt: 1, credentialBackend: "keyring" }],
    activeAccountId: "acc_1", activeMailboxId: "mb_inbox",
    mailboxes: [{ id: "mb_inbox", accountId: "acc_1", name: "Inbox", parentId: null, role: "inbox", sortOrder: 0, totalEmails: 5, unreadEmails: 0, totalThreads: 5, unreadThreads: 0 }],
    threads: ["t1", "t2", "t3", "t4", "t5"].map(thread), selectThread,
    ...initial,
  });
  render(<MailThreadList />);
  return { selectThread };
}

function row(id: string): HTMLElement { return screen.getByTestId(`mail-thread-row-${id}`); }
function expectSelected(ids: string[]) {
  for (const id of ["t1", "t2", "t3", "t4", "t5"]) {
    expect(row(id).getAttribute("data-multi-selected")).toBe(ids.includes(id) ? "true" : "false");
    expect((screen.getByRole("checkbox", { name: `Select conversation ${id}` }) as HTMLInputElement).checked).toBe(ids.includes(id));
  }
}

describe("MailThreadList conversation multi-selection", () => {
  beforeEach(() => { vi.clearAllMocks(); resetStores(); });
  afterEach(() => cleanup());

  it("Ctrl/Cmd-click toggles rows without opening them", () => {
    const { selectThread } = renderThreads();
    fireEvent.click(row("t2"), { ctrlKey: true });
    fireEvent.click(row("t4"), { metaKey: true });
    expectSelected(["t2", "t4"]);
    fireEvent.click(row("t2"), { ctrlKey: true });
    expectSelected(["t4"]);
    expect(selectThread).not.toHaveBeenCalled();
  });

  it("Shift-click selects an inclusive range from the anchor", () => {
    renderThreads();
    fireEvent.click(row("t2"), { ctrlKey: true });
    fireEvent.click(row("t5"), { shiftKey: true });
    expectSelected(["t2", "t3", "t4", "t5"]);
    fireEvent.click(row("t1"), { shiftKey: true });
    expectSelected(["t1", "t2"]);
    fireEvent.click(row("t3"), { shiftKey: true });
    expectSelected(["t2", "t3"]);
  });

  it("checkbox toggles without opening and plain click clears selection", () => {
    const { selectThread } = renderThreads();
    const checkbox = screen.getByRole("checkbox", { name: "Select conversation t1" }) as HTMLInputElement;
    fireEvent.click(checkbox);
    expectSelected(["t1"]);
    expect(selectThread).not.toHaveBeenCalled();
    fireEvent.click(row("t2"));
    expect(selectThread).toHaveBeenCalledWith("t2");
    expectSelected([]);
  });

  it.each([["Archive", "archive"], ["Junk", "junk"], ["Trash", "trash"]] as const)("applies %s to every selected conversation", async (label, kind) => {
    renderThreads();
    fireEvent.click(row("t1"), { ctrlKey: true });
    fireEvent.click(row("t3"), { ctrlKey: true });
    fireEvent.click(screen.getByRole("button", { name: `${label} selected` }));
    await waitFor(() => expect(mutateThreads).toHaveBeenCalledTimes(1));
    expect(mutateThreads).toHaveBeenCalledWith(
      [expect.objectContaining({ id: "t1" }), expect.objectContaining({ id: "t3" })],
      kind === "junk" ? { kind: "junk", junk: true } : { kind },
    );
    expectSelected([]);
  });

  it("deduplicates equivalent folder actions in a Junk view", () => {
    renderThreads({
      activeMailboxId: "mb_junk",
      mailboxes: [{ id: "mb_junk", accountId: "acc_1", name: "Junk", parentId: null, role: "junk", sortOrder: 0, totalEmails: 2, unreadEmails: 0, totalThreads: 2, unreadThreads: 0 }],
      threads: [{ ...thread("t1"), mailboxIds: ["mb_junk"] }, { ...thread("t2"), mailboxIds: ["mb_junk"] }],
    });
    fireEvent.click(row("t1"), { ctrlKey: true });
    fireEvent.click(row("t2"), { ctrlKey: true });
    expect(screen.getAllByRole("button", { name: "Not junk selected" })).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Junk selected" })).toBeNull();
  });

  it("does not offer folder mutations in an ambiguous Smart View", () => {
    useMailSmartViews.setState({ activeSmartViewId: "sv1", threads: ["t1", "t2"].map((id) => ({ thread: thread(id), reminder: null })) });
    renderThreads();
    fireEvent.click(row("t1"), { ctrlKey: true });
    expect(row("t1").getAttribute("data-multi-selected")).toBe("true");
    expect((screen.getByRole("checkbox", { name: "Select conversation t1" }) as HTMLInputElement).checked).toBe(true);
    expect(screen.getByRole("toolbar", { name: "1 conversations selected" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "Star selected" })).not.toBeNull();
    expect(screen.getByRole("button", { name: "Mark selected as read" })).not.toBeNull();
    expect(screen.queryByRole("button", { name: "Archive selected" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Trash selected" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Junk selected" })).toBeNull();
  });
});
