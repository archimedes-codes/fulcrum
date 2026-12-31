import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import {
  externalOpen,
  type AuthHeaderResult,
  type MailMessage,
  type Mailbox,
  type MailThreadDetail,
} from "../../lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    externalOpen: vi.fn().mockResolvedValue(undefined),
    mailListAccounts: vi.fn(),
    mailListIdentities: vi.fn(),
    mailGetSettings: vi.fn(),
    mailListMailboxes: vi.fn(),
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailSearch: vi.fn(),
    mailMutateMessages: vi.fn(),
    mailListSpaceLinks: vi.fn(),
    mailListSnoozes: vi.fn().mockResolvedValue([]),
    mailSnoozeThread: vi.fn(),
    mailUnsnoozeThread: vi.fn().mockResolvedValue(undefined),
    mailDownloadAttachment: vi.fn(),
  };
});

import { useMail } from "../../store/mail";
import { useMailSnooze } from "../../store/mailSnooze";
import { defaultMailSettings } from "../../store/mailOptimistic";
import { resetStores } from "../../test/resetStores";
import MailReadingPane from "./MailReadingPane";

/**
 * REGRESSION: every reply this app sends mis-threads in the recipient's client.
 *
 * RFC 5322 §3.6.4 / RFC 5256 §3 say `In-Reply-To` names the Message-ID of the
 * article being answered — a `<...@host>` string from the headers — and not the
 * provider's local handle for the record. `handleReply` was seeding the composer
 * with `latest.id`, which is the JMAP `Email` id (`M1234`), so the recipient's
 * client had nothing to correlate and showed the reply as a brand-new
 * conversation.
 *
 * The composer seed now carries the real Message-ID, with ONE deliberate
 * fallback: rows ingested before the `mail_messages.message_id` column existed
 * have `messageId: null`, and for those the JMAP id is all there is. The fallback
 * keeps those rows replyable (the old behaviour) instead of dropping the header
 * altogether, which would be strictly worse than the status quo ante.
 */
function makeMessage(over: Partial<MailMessage> = {}): MailMessage {
  return {
    id: "M500",
    accountId: "acc_1",
    threadId: "t_1",
    mailboxIds: ["mb_inbox"],
    from: [{ name: "Carol", email: "carol@example.com" }],
    to: [{ name: "Alice", email: "alice@fastmail.com" }],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: "Budget review",
    receivedAt: 1_700_000_000_000,
    sentAt: 1_700_000_000_000,
    preview: "preview",
    textBody: "the body",
    htmlBodySanitized: null,
    hasRemoteImages: false,
    isSeen: true,
    isFlagged: false,
    isDraft: false,
    isJunk: false,
    smartCategory: "people",
    authResults: null,
    listUnsubscribe: null,
    attachments: [],
    messageId: "<c500@example.com>",
    inReplyTo: [],
    references: ["<root@example.com>"],
    ...over,
  };
}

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

function makeThread(messages: MailMessage[]): MailThreadDetail {
  return {
    summary: {
      id: "t_1",
      accountId: "acc_1",
      subject: "Budget review",
      snippet: "preview",
      participants: [{ name: "Carol", email: "carol@example.com" }],
      lastReceivedAt: 1_700_000_000_000,
      messageCount: messages.length,
      unreadCount: 0,
      isFlagged: false,
      hasAttachments: false,
      smartCategory: "people",
      mailboxIds: Array.from(
        new Set(messages.flatMap((message) => message.mailboxIds)),
      ),
      spaceLinks: [],
    },
    messages,
  };
}

describe("MailReadingPane reply threading", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [
        {
          id: "acc_1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "alice@fastmail.com",
          displayName: "Alice",
          jmapAccountId: "u1",
          status: "idle",
          lastError: null,
          lastSyncedAt: 1_700_000_000_000,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc_1",
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("seeds In-Reply-To with the Message-ID, not the JMAP email id", () => {
    const openComposer = vi.fn();
    useMail.setState({ openComposer });
    useMail.setState({ activeThread: makeThread([makeMessage()]) });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /^Reply$/ }));

    expect(openComposer).toHaveBeenCalledTimes(1);
    const seed = openComposer.mock.calls[0]![0];
    expect(seed.inReplyTo).toBe("<c500@example.com>");
    expect(seed.inReplyTo).not.toBe("M500");
    expect(seed.references).toEqual(["<root@example.com>", "<c500@example.com>"]);
    expect(seed.threadId).toBe("t_1");
  });

  it("Reply All threads off the Message-ID too, and keeps the existing cc", () => {
    const openComposer = vi.fn();
    useMail.setState({ openComposer });
    useMail.setState({
      activeThread: makeThread([
        makeMessage({
          cc: [{ name: "Dan", email: "dan@example.com" }],
        }),
      ]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /Reply All/ }));

    const seed = openComposer.mock.calls[0]![0];
    expect(seed.inReplyTo).toBe("<c500@example.com>");
    expect(seed.references).toEqual(["<root@example.com>", "<c500@example.com>"]);
    // Reply All keeps everyone who is not the primary recipient: the original `to`
    // (Alice, who is not the sender) plus the original `cc` (Dan).
    expect(seed.cc).toEqual([
      { name: "Alice", email: "alice@fastmail.com" },
      { name: "Dan", email: "dan@example.com" },
    ]);
  });

  it("falls back to the JMAP id for a row ingested before message_id existed", () => {
    const openComposer = vi.fn();
    useMail.setState({ openComposer });
    useMail.setState({
      activeThread: makeThread([
        makeMessage({ messageId: null, references: [] }),
      ]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /^Reply$/ }));

    const seed = openComposer.mock.calls[0]![0];
    expect(seed.inReplyTo).toBe("M500");
    // No Message-ID means nothing to append: the chain is exactly what was stored.
    expect(seed.references).toEqual([]);
  });

  it("threads off the LATEST message, not the first one in the thread", () => {
    const openComposer = vi.fn();
    useMail.setState({ openComposer });
    useMail.setState({
      activeThread: makeThread([
        makeMessage({ id: "M1", messageId: "<first@example.com>" }),
        makeMessage({ id: "M2", messageId: "<last@example.com>" }),
      ]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /^Reply$/ }));

    const seed = openComposer.mock.calls[0]![0];
    expect(seed.inReplyTo).toBe("<last@example.com>");
    expect(seed.references).toEqual(["<root@example.com>", "<last@example.com>"]);
  });
});

/**
 * REGRESSION: a saved draft could not be continued.
 *
 * `MailMessage.isDraft` existed on the wire and was referenced NOWHERE in `src/`,
 * so the Drafts mailbox rendered exactly like the Inbox and the reading pane had no
 * idea the message under the cursor was a draft the user had written. Pressing
 * Reply on it took the ordinary reply path: `inReplyTo: draft.id`, no `draftId`. The
 * composer then autosaved a BRAND-NEW draft — a second message in Drafts, with the
 * original still sitting there. Close the composer or restart the app and the draft
 * was unreachable: no surface in the app could open an existing draft.
 *
 * A draft row is now recognised, offered as "Edit draft", and Reply delegates to
 * `editDraft` so the existing draft is re-opened under its own id and the next save
 * supersedes it in place.
 */
describe("MailReadingPane drafts are editable", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [
        {
          id: "acc_1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "alice@fastmail.com",
          displayName: "Alice",
          jmapAccountId: "u1",
          status: "idle",
          lastError: null,
          lastSyncedAt: 1_700_000_000_000,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc_1",
      identities: [
        {
          id: "id_1",
          accountId: "acc_1",
          name: "Alice",
          email: "alice@fastmail.com",
          replyTo: [],
          textSignature: "",
          htmlSignature: "",
          mayDelete: false,
        },
      ],
    });
  });

  afterEach(() => {
    cleanup();
  });

  /** A Drafts-mailbox row: the user's own unfinished message. */
  function makeDraft(over: Partial<MailMessage> = {}): MailMessage {
    return makeMessage({
      id: "M_DRAFT",
      isDraft: true,
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBodySanitized: "<p>still writing this</p>",
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [{ name: "Dan", email: "dan@example.com" }],
      bcc: [],
      references: [],
      inReplyTo: ["<root@example.com>"],
      attachments: [
        {
          blobId: "blob_1",
          partId: "a1",
          name: "roadmap.pdf",
          mimeType: "application/pdf",
          size: 1200,
          cid: null,
          isInline: false,
        },
      ],
      ...over,
    });
  }

  it("offers an Edit draft action for a draft", () => {
    useMail.setState({ activeThread: makeThread([makeDraft()]) });

    render(<MailReadingPane />);

    expect(screen.getByRole("button", { name: /Edit draft/ })).toBeTruthy();
  });

  it("does NOT offer Edit draft for an ordinary received message", () => {
    useMail.setState({ activeThread: makeThread([makeMessage()]) });

    render(<MailReadingPane />);

    expect(screen.queryByRole("button", { name: /Edit draft/ })).toBeNull();
  });

  it("clicking Edit draft re-opens the stored draft under its own id", () => {
    const editDraft = vi.fn();
    useMail.setState({ editDraft, activeThread: makeThread([makeDraft()]) });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /Edit draft/ }));

    expect(editDraft).toHaveBeenCalledTimes(1);
    expect(editDraft.mock.calls[0]![0]).toMatchObject({
      draftId: "M_DRAFT",
      accountId: "acc_1",
      threadId: "t_1",
      subject: "Quarterly roadmap (unfinished)",
      textBody: "still writing this",
      htmlBody: "<p>still writing this</p>",
      to: [{ name: "Carol", email: "carol@example.com" }],
      cc: [{ name: "Dan", email: "dan@example.com" }],
      attachmentBlobIds: ["blob_1"],
    });
  });

  it("Reply on a draft EDITS it instead of composing a duplicate", () => {
    // The heart of the finding. `openComposer` with no `draftId` is a NEW message:
    // autosave mints a second draft and the original is orphaned in Drafts.
    const openComposer = vi.fn();
    const editDraft = vi.fn();
    useMail.setState({
      openComposer,
      editDraft,
      activeThread: makeThread([makeDraft()]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /^Reply$/ }));

    expect(editDraft).toHaveBeenCalledTimes(1);
    expect(editDraft.mock.calls[0]![0]).toMatchObject({ draftId: "M_DRAFT" });
    expect(openComposer).not.toHaveBeenCalled();
  });

  it("Reply All on a draft edits it too", () => {
    const openComposer = vi.fn();
    const editDraft = vi.fn();
    useMail.setState({
      openComposer,
      editDraft,
      activeThread: makeThread([makeDraft()]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /Reply All/ }));

    expect(editDraft).toHaveBeenCalledTimes(1);
    expect(openComposer).not.toHaveBeenCalled();
  });

  it("Reply on a NON-draft still composes a fresh reply (regression guard)", () => {
    // The other half of the fix: `isDraft` must not become a blanket switch that
    // breaks replying to real incoming mail. A received message has no draft to
    // edit, and routing it through `editDraft` would need a `draftId` that does
    // not exist.
    const openComposer = vi.fn();
    const editDraft = vi.fn();
    useMail.setState({
      openComposer,
      editDraft,
      activeThread: makeThread([makeMessage({ isDraft: false })]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: /^Reply$/ }));

    expect(openComposer).toHaveBeenCalledTimes(1);
    expect(editDraft).not.toHaveBeenCalled();
    expect(openComposer.mock.calls[0]![0]).not.toHaveProperty("draftId");
  });

  it("linkifies plain-text email URLs with hover safety preview and opens them via externalOpen", () => {
    vi.mocked(externalOpen).mockClear();
    useMail.setState({
      activeThread: makeThread([
        makeMessage({
          htmlBodySanitized: null,
          textBody: "Review https://github.com/org/repo/pull/99 before merging.",
          from: [{ name: "GitHub", email: "noreply@github.com" }],
        }),
      ]),
    });

    render(<MailReadingPane />);

    expect(screen.getByTestId("mail-plain-text-body").className).toContain(
      "bg-white",
    );

    const linkBtn = screen.getByRole("button", {
      name: "https://github.com/org/repo/pull/99",
    });
    fireEvent.mouseEnter(linkBtn);
    const preview = screen.getByTestId("email-link-hover-preview");
    expect(preview.textContent).toContain("github.com");
    expect(preview.textContent).toContain("Matches sender");

    fireEvent.click(linkBtn);
    expect(externalOpen).toHaveBeenCalledWith(
      "https://github.com/org/repo/pull/99",
    );
  });
});

/**
 * FIX A (P1 SECURITY): a remembered sender domain must not be enough on its own.
 *
 * `From:` is attacker-chosen — the header a user sees is not evidence of who sent
 * the message. `remoteImageAllowedDomains` is a per-DOMAIN opt-in, so honouring it
 * on the strength of the visible `From:` alone lets a forged header claiming a
 * remembered domain switch on remote tracking pixels without any click. The auth
 * verdict is the only thing in the record that ties that header to a signer, so
 * the remembered-domain shortcut is gated on it: DMARC `pass` only (SPF and DKIM
 * are deliberately excluded — SPF passes on forwarders and on unaligned
 * third-party senders, and an unaligned DKIM `pass` does not vouch for `From:`,
 * so neither does vouch for the visible header), and NO verdict at all means no
 * shortcut, which leaves the manual "Load remote images" prompt standing.
 *
 * The verdicts arrive as raw header strings (`AuthHeaderResult`), so the
 * comparison is case-insensitive.
 */
describe("MailReadingPane remote-image auto-load is gated on authentication", () => {
  const REMOTE_HTML =
    '<p>Hello</p><img alt="Pixel" data-remote-src="https://cdn.github.com/p.png">';

  function renderFromGitHub(authResults: AuthHeaderResult | null) {
    resetStores();
    useMail.setState({
      accounts: [
        {
          id: "acc_1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "alice@fastmail.com",
          displayName: "Alice",
          jmapAccountId: "u1",
          status: "idle",
          lastError: null,
          lastSyncedAt: 1_700_000_000_000,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc_1",
      settings: { ...defaultMailSettings(), remoteImageAllowedDomains: ["github.com"] },
      activeThread: makeThread([
        makeMessage({
          htmlBodySanitized: REMOTE_HTML,
          hasRemoteImages: true,
          from: [{ name: "GitHub", email: "noreply@github.com" }],
          authResults,
        }),
      ]),
    });
    render(<MailReadingPane />);
    return (screen.getByTitle("Email message") as HTMLIFrameElement).getAttribute(
      "srcdoc",
    ) ?? "";
  }

  it("auto-loads for a remembered domain when DMARC passes (case-insensitive)", () => {
    const srcDoc = renderFromGitHub({
      spf: "pass",
      dkim: "pass",
      dmarc: "PASS",
      raw: "github.com; spf=pass dkim=pass dmarc=PASS",
    });
    expect(srcDoc).toContain("img-src data: https:");
    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();
  });

  it("does NOT auto-load when DKIM passes unaligned and DMARC fails", () => {
    const srcDoc = renderFromGitHub({
      spf: "none",
      dkim: "pass",
      dmarc: "fail",
      raw: "attacker.com; spf=none dkim=pass dmarc=fail",
    });
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });

  it("does NOT auto-load when DKIM passes but DMARC is missing", () => {
    const srcDoc = renderFromGitHub({
      spf: "none",
      dkim: "PASS",
      dmarc: null,
      raw: "attacker.com; spf=none dkim=PASS",
    });
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });

  it("does NOT auto-load when DMARC and DKIM both fail, even though SPF passes", () => {
    const srcDoc = renderFromGitHub({
      spf: "pass",
      dkim: "fail",
      dmarc: "fail",
      raw: "github.com; spf=pass dkim=fail dmarc=fail",
    });
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });

  it("does NOT auto-load when there is no auth verdict at all", () => {
    const srcDoc = renderFromGitHub(null);
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });

  it("does NOT auto-load when the verdicts are all null", () => {
    const srcDoc = renderFromGitHub({
      spf: null,
      dkim: null,
      dmarc: null,
      raw: null,
    });
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });
});

/**
 * The global `remoteImagesEnabledByDefault` setting ORs with the per-domain
 * decision: when the user opted in globally, EVERY message auto-loads its
 * deferred images — even from an unlisted sender with no DMARC verdict — and
 * the blocked banner is suppressed. With the field false the existing
 * domain/DMARC gate is unchanged.
 */
describe("MailReadingPane remote-images globally enabled by default", () => {
  const REMOTE_HTML =
    '<p>Hello</p><img alt="Pixel" data-remote-src="https://cdn.tracker.example/p.png">';

  function renderFromUnlistedSender(globalEnabled: boolean) {
    resetStores();
    useMail.setState({
      accounts: [
        {
          id: "acc_1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "alice@fastmail.com",
          displayName: "Alice",
          jmapAccountId: "u1",
          status: "idle",
          lastError: null,
          lastSyncedAt: 1_700_000_000_000,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc_1",
      settings: {
        ...defaultMailSettings(),
        remoteImagesEnabledByDefault: globalEnabled,
        // The sender's domain is deliberately NOT in the allowlist.
        remoteImageAllowedDomains: ["github.com"],
      },
      activeThread: makeThread([
        makeMessage({
          htmlBodySanitized: REMOTE_HTML,
          hasRemoteImages: true,
          from: [{ name: "Tracker", email: "px@tracker.example" }],
          // Missing DMARC verdict: no authentication evidence at all.
          authResults: null,
        }),
      ]),
    });
    render(<MailReadingPane />);
    return (screen.getByTitle("Email message") as HTMLIFrameElement).getAttribute(
      "srcdoc",
    ) ?? "";
  }

  it("auto-loads deferred HTTPS images for an unlisted, unauthenticated sender", () => {
    const srcDoc = renderFromUnlistedSender(true);
    expect(srcDoc).toContain('src="https://cdn.tracker.example/p.png"');
    expect(srcDoc).toContain("img-src data: https:");
    expect(srcDoc).not.toContain("data-remote-src=");
    expect(screen.queryByText(/Remote images blocked/i)).toBeNull();
  });

  it("keeps the same sender blocked when the global field is false", () => {
    const srcDoc = renderFromUnlistedSender(false);
    expect(srcDoc).not.toContain("img-src data: https:");
    expect(srcDoc).toContain(
      'data-remote-src="https://cdn.tracker.example/p.png"',
    );
    expect(screen.getByText(/Remote images blocked/i)).toBeTruthy();
  });
});

/**
 * THE TRIAGE BAR. There was previously no test of it at all — the only
 * action-bar case covered the reply group — so the new Junk/Not junk button
 * (and its `isJunk`-driven label flip) needed a `describe` of its own. The
 * label is read from the loaded messages, not the server: after the optimistic
 * flip the button must already read the other way.
 */
describe("MailReadingPane triage action bar", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [
        {
          id: "acc_1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "alice@fastmail.com",
          displayName: "Alice",
          jmapAccountId: "u1",
          status: "idle",
          lastError: null,
          lastSyncedAt: 1_700_000_000_000,
          credentialBackend: "keyring",
        },
      ],
      activeAccountId: "acc_1",
      mailboxes: MAILBOXES,
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("keeps the open folder authoritative for a mixed-role scoped search", () => {
    const thread = makeThread([
      makeMessage({ mailboxIds: ["mb_inbox", "mb_trash"], isJunk: false }),
    ]);
    useMail.setState({
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      searchResults: [thread.summary],
      activeThread: thread,
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(readingPane.getByRole("button", { name: "Archive" })).toBeTruthy();
    expect(readingPane.queryByRole("button", { name: "Inbox" })).toBeNull();
    expect(readingPane.getByRole("button", { name: "Trash" })).toBeTruthy();
    expect(readingPane.getByRole("button", { name: "Junk" })).toBeTruthy();
  });

  it("keeps a single-known-role search result contextual", () => {
    const thread = makeThread([
      makeMessage({ mailboxIds: ["mb_archive"], isJunk: false }),
    ]);
    useMail.setState({
      activeAccountId: "acc_1",
      activeMailboxId: null,
      searchResults: [thread.summary],
      activeThread: thread,
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(readingPane.getByRole("button", { name: "Inbox" })).toBeTruthy();
    expect(readingPane.queryByRole("button", { name: "Archive" })).toBeNull();
  });

  it("keeps Archive and Trash available in an opened custom label reading view", () => {
    const customMailboxes = MAILBOXES.map((mailbox) =>
      mailbox.id === "mb_inbox"
        ? { ...mailbox, id: "mb_label", name: "Receipts", role: null }
        : mailbox,
    );
    const thread = makeThread([
      makeMessage({
        mailboxIds: ["mb_label", "mb_archive", "mb_trash"],
        isJunk: false,
      }),
    ]);
    useMail.setState({
      mailboxes: customMailboxes,
      activeAccountId: "acc_1",
      activeMailboxId: "mb_label",
      activeThread: thread,
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(readingPane.getByRole("button", { name: "Archive" })).toBeTruthy();
    expect(readingPane.getByRole("button", { name: "Trash" })).toBeTruthy();
    expect(readingPane.getByRole("button", { name: "Junk" })).toBeTruthy();
  });

  it("offers Inbox and restores an archived conversation", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeMailboxId: "mb_archive",
      activeThread: makeThread([
        makeMessage({ mailboxIds: ["mb_archive"] }),
      ]),
    });

    render(<MailReadingPane />);

    fireEvent.click(
      within(screen.getByTestId("mail-reading-pane")).getByRole("button", {
        name: "Inbox",
      }),
    );
    expect(mutateSelected).toHaveBeenCalledWith(["M500"], {
      kind: "restoreToInbox",
    });
  });

  it("offers Not junk for a conversation in Junk", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeMailboxId: "mb_junk",
      activeThread: makeThread([
        makeMessage({ mailboxIds: ["mb_junk"], isJunk: true }),
      ]),
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    const notJunk = readingPane.getByRole("button", { name: "Not junk" });
    expect(notJunk).toBeTruthy();
    fireEvent.click(notJunk);
    expect(mutateSelected).toHaveBeenCalledWith(["M500"], {
      kind: "junk",
      junk: false,
    });
  });

  it("omits Trash for a conversation in Trash", () => {
    useMail.setState({
      activeMailboxId: "mb_trash",
      activeThread: makeThread([
        makeMessage({ mailboxIds: ["mb_trash"] }),
      ]),
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(readingPane.queryByRole("button", { name: "Trash" })).toBeNull();
    expect(readingPane.getByRole("button", { name: "Inbox" })).toBeTruthy();
  });

  it("omits the archive slot when it duplicates the dedicated Not junk mutation", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeMailboxId: "mb_junk",
      activeThread: makeThread([
        makeMessage({ mailboxIds: ["mb_junk"], isJunk: true }),
      ]),
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    const notJunk = readingPane.getByRole("button", { name: "Not junk" });
    expect(notJunk).toBeTruthy();
    expect(readingPane.queryByRole("button", { name: "Archive" })).toBeNull();
    fireEvent.click(notJunk);
    expect(mutateSelected).toHaveBeenCalledWith(["M500"], {
      kind: "junk",
      junk: false,
    });
  });

  it("offers Junk for a thread whose messages are not junk", () => {
    useMail.setState({
      activeThread: makeThread([makeMessage({ isJunk: false })]),
    });

    render(<MailReadingPane />);

    expect(screen.getByRole("button", { name: "Junk" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Not junk" })).toBeNull();
  });

  it("keeps context actions out of the active snoozed view and offers Unsnooze", () => {
    const thread = makeThread([makeMessage()]).summary;
    useMail.setState({
      activeAccountId: "acc_1",
      activeMailboxId: "mb_inbox",
      activeThread: { summary: thread, messages: [makeMessage()] },
    });
    useMailSnooze.setState({
      snoozedViewActive: true,
      snoozes: [
        {
          accountId: "acc_1",
          threadId: thread.id,
          untilMs: 1_700_000_000_000,
          sinceMs: 1_700_000_000_000,
          noReply: false,
          createdAt: 1_700_000_000_000,
          thread,
        },
      ],
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(
      readingPane.getByRole("button", { name: "Unsnooze" }),
    ).toBeTruthy();
    expect(
      readingPane.queryByRole("button", { name: "Archive" }),
    ).toBeNull();
    expect(readingPane.queryByRole("button", { name: "Trash" })).toBeNull();
  });

  it("uses message junk state, not a junk folder, while the snoozed view is active", () => {
    const thread = makeThread([
      makeMessage({ mailboxIds: ["mb_junk"], isJunk: false }),
    ]);
    useMail.setState({
      activeAccountId: "acc_1",
      activeMailboxId: "mb_junk",
      activeThread: thread,
    });
    useMailSnooze.setState({
      snoozedViewActive: true,
      snoozes: [
        {
          accountId: "acc_1",
          threadId: thread.summary.id,
          untilMs: 1_700_000_000_000,
          sinceMs: 1_700_000_000_000,
          noReply: false,
          createdAt: 1_700_000_000_000,
          thread: thread.summary,
        },
      ],
    });

    render(<MailReadingPane />);

    const readingPane = within(screen.getByTestId("mail-reading-pane"));
    expect(readingPane.getByRole("button", { name: "Junk" })).toBeTruthy();
    expect(readingPane.queryByRole("button", { name: "Not junk" })).toBeNull();
    expect(readingPane.queryByRole("button", { name: "Archive" })).toBeNull();
    expect(readingPane.queryByRole("button", { name: "Trash" })).toBeNull();
  });

  it("offers Not junk when every message in the thread is junk", () => {
    useMail.setState({
      activeThread: makeThread([makeMessage({ isJunk: true })]),
    });

    render(<MailReadingPane />);

    expect(screen.getByRole("button", { name: "Not junk" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Junk" })).toBeNull();
  });

  it("clicking Junk dispatches { kind: junk, junk: true } over every message id", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeThread: makeThread([makeMessage({ isJunk: false })]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: "Junk" }));

    expect(mutateSelected).toHaveBeenCalledWith(["M500"], {
      kind: "junk",
      junk: true,
    });
  });

  it("offers Not junk for a MIXED conversation (junk message + clean reply) so the junk message can be rescued", () => {
    // The P1 finding: `allJunk` made a conversation containing a junk message
    // AND the user's own reply offer "Junk" — which would then report the
    // reply as junk too. The verb keys off ANY junk, and "Not junk" rescues
    // every message in the conversation.
    useMail.setState({
      activeThread: makeThread([
        makeMessage({ id: "M500", isJunk: false }),
        makeMessage({ id: "M501", isJunk: true }),
      ]),
    });

    render(<MailReadingPane />);

    expect(screen.getByRole("button", { name: "Not junk" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Junk" })).toBeNull();
  });

  it("clicking Not junk on a mixed conversation dispatches over every message id", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeThread: makeThread([
        makeMessage({ id: "M500", isJunk: false }),
        makeMessage({ id: "M501", isJunk: true }),
      ]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: "Not junk" }));

    expect(mutateSelected).toHaveBeenCalledWith(["M500", "M501"], {
      kind: "junk",
      junk: false,
    });
  });

  it("clicking Not junk dispatches { kind: junk, junk: false }", () => {
    const mutateSelected = vi.fn().mockResolvedValue(undefined);
    useMail.setState({
      mutateSelected,
      activeThread: makeThread([makeMessage({ isJunk: true })]),
    });

    render(<MailReadingPane />);
    fireEvent.click(screen.getByRole("button", { name: "Not junk" }));

    expect(mutateSelected).toHaveBeenCalledWith(["M500"], {
      kind: "junk",
      junk: false,
    });
  });
});

describe("MailReadingPane reply action bar", () => {
  beforeEach(() => {
    resetStores();
  });

  afterEach(() => {
    cleanup();
  });

  it("wraps Reply / Reply All / Forward instead of clipping on narrow reading panes", () => {
    useMail.setState({
      activeAccountId: "acc_1",
      activeThreadId: "t_1",
      activeThread: makeThread([makeMessage()]),
    });

    render(<MailReadingPane />);

    const group = screen.getByTestId("mail-reply-actions");
    expect(group.className).toContain("flex-wrap");
    expect(screen.getByRole("button", { name: /^Reply$/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Reply All$/i })).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Forward$/i })).toBeTruthy();
  });

  it("places Reply/Forward inside each expanded message card and replies to that specific message with quoted text", () => {
    const openComposer = vi.fn();
    useMail.setState({
      openComposer,
      activeAccountId: "acc_1",
      activeThreadId: "t_1",
      activeThread: makeThread([
        makeMessage({
          id: "M100",
          messageId: "<m100@example.com>",
          references: [],
          from: [{ name: "First Sender", email: "first@example.com" }],
          textBody: "First message body",
          preview: "First message body",
        }),
        makeMessage({
          id: "M200",
          messageId: "<m200@example.com>",
          references: ["<m100@example.com>"],
          from: [{ name: "Second Sender", email: "second@example.com" }],
          textBody: "Second message body",
          preview: "Second message body",
        }),
      ]),
    });

    render(<MailReadingPane />);

    // Expand the earlier message in the thread.
    fireEvent.click(screen.getByTestId("mail-message-folded-M100"));
    const firstCard = screen.getByTestId("mail-message-expanded-M100");
    const firstReplyBtn = firstCard.querySelector(
      '[data-testid="mail-reply-actions"] button',
    );
    expect(firstReplyBtn).toBeTruthy();
    fireEvent.click(firstReplyBtn!);

    expect(openComposer).toHaveBeenCalledTimes(1);
    const seed = openComposer.mock.calls[0]![0];
    expect(seed.to).toEqual([
      { name: "First Sender", email: "first@example.com" },
    ]);
    expect(seed.inReplyTo).toBe("<m100@example.com>");
    expect(seed.textBody).toContain("First Sender <first@example.com> wrote:");
    expect(seed.textBody).toContain("> First message body");
  });

  it("swaps message display order between oldest-first and newest-first", async () => {
    const saveSettings = vi.fn().mockImplementation(async (updater) => {
      const next =
        typeof updater === "function"
          ? updater(useMail.getState().settings)
          : updater;
      if (next) useMail.setState({ settings: next });
    });
    useMail.setState({
      saveSettings,
      activeAccountId: "acc_1",
      activeThreadId: "t_1",
      activeThread: makeThread([
        makeMessage({ id: "M100", receivedAt: 1_000, preview: "Older" }),
        makeMessage({ id: "M200", receivedAt: 2_000, preview: "Newer" }),
      ]),
    });

    render(<MailReadingPane />);

    const messageNodes = () =>
      Array.from(
        document.querySelectorAll('[data-testid^="mail-message-folded-"], [data-testid^="mail-message-expanded-"]'),
      ).map((el) => el.getAttribute("data-testid"));

    expect(messageNodes()).toEqual([
      "mail-message-folded-M100",
      "mail-message-expanded-M200",
    ]);

    const toggle = screen.getByTestId("mail-thread-order-toggle");
    expect(toggle.textContent).toContain("Oldest first");
    fireEvent.click(toggle);

    expect(saveSettings).toHaveBeenCalledTimes(1);
    expect(messageNodes()).toEqual([
      "mail-message-expanded-M200",
      "mail-message-folded-M100",
    ]);
    expect(toggle.textContent).toContain("Newest first");
  });
});
