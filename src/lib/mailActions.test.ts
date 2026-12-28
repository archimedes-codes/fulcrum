import { describe, expect, it } from "vitest";
import type { Mailbox } from "./tauri";
import { mailboxContextForThread } from "./mailActions";

const MAILBOXES: Mailbox[] = ["inbox", "archive", "trash", "junk"].map(
  (role, index) => ({
    id: `mb_${role}`,
    accountId: "acc_1",
    name: role,
    parentId: null,
    role,
    sortOrder: index,
    totalEmails: 1,
    unreadEmails: 0,
    totalThreads: 1,
    unreadThreads: 0,
  }),
);

describe("mailboxContextForThread", () => {
  it("uses the open folder for a mixed-folder thread", () => {
    expect(
      mailboxContextForThread(
        ["mb_inbox", "mb_archive"],
        MAILBOXES,
        "mb_archive",
      ),
    ).toEqual({ role: "archive", ambiguous: false });
  });

  it("uses a single known role outside the open folder", () => {
    expect(
      mailboxContextForThread(["mb_archive"], MAILBOXES, "mb_inbox"),
    ).toEqual({ role: "archive", ambiguous: false });
  });

  it("marks multiple known roles as ambiguous outside the open folder", () => {
    expect(
      mailboxContextForThread(["mb_inbox", "mb_archive"], MAILBOXES, null),
    ).toEqual({ role: null, ambiguous: true });
  });

  it("retains the legacy fallback for a role-less active mailbox with one known role but no other membership", () => {
    const customMailboxes = MAILBOXES.map((mailbox) =>
      mailbox.id === "mb_inbox" ? { ...mailbox, role: null } : mailbox,
    );

    expect(
      mailboxContextForThread(
        ["mb_inbox"],
        customMailboxes,
        "mb_inbox",
        "acc_1",
      ),
    ).toEqual({ role: null, ambiguous: false });
  });

  it("retains the legacy fallback for role-less labels with no known roles", () => {
    const customMailboxes = MAILBOXES.map((mailbox) =>
      mailbox.id === "mb_inbox"
        ? { ...mailbox, id: "mb_label", name: "Receipts", role: null }
        : mailbox,
    );

    expect(
      mailboxContextForThread(
        ["mb_label"],
        customMailboxes,
        "mb_label",
        "acc_1",
      ),
    ).toEqual({ role: null, ambiguous: false });
  });

  it("keeps an opened role-less custom label valid with known thread roles", () => {
    const customMailboxes = MAILBOXES.map((mailbox) =>
      mailbox.id === "mb_inbox"
        ? { ...mailbox, id: "mb_label", name: "Receipts", role: null }
        : mailbox,
    );

    expect(
      mailboxContextForThread(
        ["mb_label", "mb_archive"],
        customMailboxes,
        "mb_label",
        "acc_1",
      ),
    ).toEqual({ role: null, ambiguous: false });
    expect(
      mailboxContextForThread(
        ["mb_label", "mb_trash"],
        customMailboxes,
        "mb_label",
        "acc_1",
      ),
    ).toEqual({ role: null, ambiguous: false });
  });

  it("uses the open Archive folder for a scoped Archive+Sent search result", () => {
    const sentMailbox: Mailbox = {
      ...MAILBOXES[0]!,
      id: "mb_sent",
      name: "Sent",
      role: "sent",
    };
    expect(
      mailboxContextForThread(
        ["mb_archive", "mb_sent"],
        [...MAILBOXES, sentMailbox],
        "mb_archive",
      ),
    ).toEqual({ role: "archive", ambiguous: false });
  });

  it("marks Archive+Sent as ambiguous when search has no open folder", () => {
    const sentMailbox: Mailbox = {
      ...MAILBOXES[0]!,
      id: "mb_sent",
      name: "Sent",
      role: "sent",
    };
    expect(
      mailboxContextForThread(
        ["mb_archive", "mb_sent"],
        [...MAILBOXES, sentMailbox],
        null,
      ),
    ).toEqual({ role: null, ambiguous: true });
  });

  it("keeps a known active system role authoritative in a normal folder view", () => {
    expect(
      mailboxContextForThread(
        ["mb_inbox", "mb_archive"],
        MAILBOXES,
        "mb_inbox",
        "acc_1",
      ),
    ).toEqual({ role: "inbox", ambiguous: false });
  });

  it("does not match provider-local mailbox IDs from another account", () => {
    const foreignMailbox = {
      ...MAILBOXES.find((mailbox) => mailbox.id === "mb_archive")!,
      accountId: "acc_2",
    };

    expect(
      mailboxContextForThread(
        ["mb_archive"],
        [foreignMailbox],
        "mb_archive",
        "acc_1",
      ),
    ).toEqual({ role: null, ambiguous: false });
  });

  it("retains the legacy fallback when no mailbox metadata is usable", () => {
    expect(mailboxContextForThread(["mb_inbox"], [], "mb_inbox")).toEqual({
      role: null,
      ambiguous: false,
    });
    expect(mailboxContextForThread([], MAILBOXES, null)).toEqual({
      role: null,
      ambiguous: false,
    });
  });
});
