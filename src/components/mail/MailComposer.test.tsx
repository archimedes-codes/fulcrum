import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { MailAccount, MailIdentity, SavedDraft } from "../../lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailListAccounts: vi.fn(),
    mailListIdentities: vi.fn(),
    mailGetSettings: vi.fn(),
    mailListMailboxes: vi.fn(),
    mailListThreads: vi.fn(),
    mailGetThread: vi.fn(),
    mailSearch: vi.fn(),
    mailMutateMessages: vi.fn(),
    mailSaveDraft: vi.fn(),
    mailDeleteDraft: vi.fn(),
    mailQueueSend: vi.fn(),
    mailCancelSend: vi.fn(),
    mailListOutbox: vi.fn(),
    mailDownloadAttachment: vi.fn(),
    mailUploadAttachment: vi.fn(),
    mailSyncNow: vi.fn(),
  };
});

import { mailDeleteDraft, mailSaveDraft, mailUploadAttachment } from "@/lib/tauri";
import { useMail } from "../../store/mail";
import { resetStores } from "../../test/resetStores";
import MailComposer from "./MailComposer";

const ACCOUNT_1: MailAccount = {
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
};

const IDENTITY_1: MailIdentity = {
  id: "id_1",
  accountId: "acc_1",
  name: "Alice",
  email: "alice@fastmail.com",
  replyTo: [],
  textSignature: "",
  htmlSignature: "",
  mayDelete: false,
};

function fieldValue(label: string): string {
  const el = screen.getByLabelText(label);
  expect(el).toBeInstanceOf(HTMLInputElement);
  return (el as HTMLInputElement).value;
}

function bodyValue(): string {
  const el = screen.getByLabelText("Message");
  expect(el).toBeInstanceOf(HTMLTextAreaElement);
  return (el as HTMLTextAreaElement).value;
}

/**
 * REGRESSION: composer autosave used to destroy what the user had just typed.
 *
 * `saveDraft` wrote only `{ draftId, threadId }` onto the store's
 * `composerDraft` copy, whose `to`/`subject`/`textBody` were still the pre-edit
 * values `openComposer` seeded. `draftKey` embedded that freshly minted
 * `draftId`, so the key flipped `new:` → `M_saved:`, the re-sync effect fired,
 * and it re-seeded To/Subject/body from the stale store copy and cleared
 * `dirtyRef`. Net effect: ~1.2s after the first keystroke in a NEW composer the
 * typed recipient, subject and body were replaced by empty strings.
 *
 * The two halves of the fix this pins:
 *  1. `saveDraft` writes the FULL draft argument back, so the store copy is
 *     never staler than what was just persisted;
 *  2. `draftKey` no longer depends on the volatile minted id, so an id mint can
 *     never re-seed the fields — while a genuine draft switch (an agent
 *     draft-ready, or wave 6's `editDraft`) still changes the key and re-seeds.
 */
describe("MailComposer autosave", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    vi.useFakeTimers();

    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      identities: [IDENTITY_1],
    });
    vi.mocked(mailSaveDraft).mockResolvedValue({
      draftEmailId: "M_saved",
      threadId: "T_saved",
      cleanupWarning: null,
    } satisfies SavedDraft);
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  /** Fire the 1200 ms autosave timer and flush the promise chain it resolves. */
  async function flushAutosave() {
    await act(async () => {
      vi.advanceTimersByTime(1500);
    });
    for (let turn = 0; turn < 3; turn += 1) {
      await act(async () => {
        await Promise.resolve();
      });
    }
  }

  it("keeps typed recipients, subject and body after the autosave resolves and records the minted draft id", async () => {
    useMail.getState().openComposer();
    render(<MailComposer />);

    fireEvent.change(screen.getByLabelText("To"), {
      target: { value: "carol@example.com" },
    });
    fireEvent.change(screen.getByLabelText("Subject"), {
      target: { value: "Quarterly roadmap" },
    });
    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "Let us review Q4." },
    });

    await flushAutosave();

    expect(mailSaveDraft).toHaveBeenCalledTimes(1);
    expect(fieldValue("To")).toBe("carol@example.com");
    expect(fieldValue("Subject")).toBe("Quarterly roadmap");
    expect(bodyValue()).toBe("Let us review Q4.");

    // The minted id still lands in the store, so Send reuses the saved draft.
    const stored = useMail.getState().composerDraft;
    expect(stored?.draftId).toBe("M_saved");
    expect(stored?.to).toEqual([{ name: null, email: "carol@example.com" }]);
    expect(stored?.subject).toBe("Quarterly roadmap");
    expect(stored?.textBody).toBe("Let us review Q4.");
  });

  /**
   * REGRESSION (thread `PRRT_kwDOUl7Qls6_Xhlb`): an edited draft kept its OLD HTML.
   *
   * `draftSeedFromMessage` maps `htmlBody` ← `htmlBodySanitized` and `get_draft`
   * returns the same, while `buildDraftPayload` spreads `...current` and overwrites
   * only `identityId/to/cc/bcc/subject/textBody/attachmentBlobIds` — so `htmlBody`
   * was NEVER updated on the edit path. Saving wrote the edited plaintext alongside
   * the pre-edit HTML, and an HTML reader (every mail client that prefers the
   * `text/html` part) kept showing wording the user had deleted: a silent
   * sender/recipient content divergence.
   *
   * The composer edits plaintext only, so it can never vouch for an HTML part after
   * a body edit — the part is dropped the moment the body text moves. A subject-only
   * edit leaves it alone, because then it still matches.
   */
  it("drops the HTML part when the user edits the body, so it cannot go stale", async () => {
    useMail.getState().openComposer({
      draftId: "M_existing",
      subject: "Quarterly roadmap",
      textBody: "the wording before the edit",
      htmlBody: "<p>the wording before the edit</p>",
    });
    render(<MailComposer />);

    fireEvent.change(screen.getByLabelText("Message"), {
      target: { value: "the wording AFTER the edit" },
    });
    await flushAutosave();

    expect(mailSaveDraft).toHaveBeenCalledTimes(1);
    const payload = vi.mocked(mailSaveDraft).mock.calls[0]?.[0];
    expect(payload?.textBody).toBe("the wording AFTER the edit");
    // The stale part is gone from the WIRE payload...
    expect(payload?.htmlBody).toBeNull();
    // ...and from the store copy, so a later Send cannot queue it either.
    expect(useMail.getState().composerDraft?.htmlBody).toBeNull();
  });

  it("keeps the HTML part when the body text is untouched (a subject-only edit)", async () => {
    // The other half of the rule: dropping the part is about STALENESS, not about
    // never round-tripping HTML. Change only the subject and the `text/html` part
    // still describes the body, so the draft keeps being a multipart message.
    useMail.getState().openComposer({
      draftId: "M_existing",
      subject: "Quarterly roadmap",
      textBody: "unchanged body",
      htmlBody: "<p>unchanged body</p>",
    });
    render(<MailComposer />);

    fireEvent.change(screen.getByLabelText("Subject"), {
      target: { value: "Quarterly roadmap v2" },
    });
    await flushAutosave();

    const payload = vi.mocked(mailSaveDraft).mock.calls[0]?.[0];
    expect(payload?.subject).toBe("Quarterly roadmap v2");
    expect(payload?.htmlBody).toBe("<p>unchanged body</p>");
  });

  /**
   * Wave 6's `editDraft` path opens a DIFFERENT draft in the same composer and
   * must re-seed. It does so through `openComposer`, which bumps `composerSeed`,
   * so this pins the property the key must keep: a real draft switch changes it.
   */
  it("re-seeds when openComposer installs a different draft (the editDraft path)", async () => {
    useMail.getState().openComposer();
    render(<MailComposer />);

    fireEvent.change(screen.getByLabelText("To"), {
      target: { value: "typist@example.com" },
    });
    await flushAutosave();
    expect(fieldValue("To")).toBe("typist@example.com");
    expect(useMail.getState().composerDraft?.draftId).toBe("M_saved");

    act(() => {
      useMail.getState().openComposer({
        draftId: "M_existing",
        threadId: "T_existing",
        to: [{ name: "Dan", email: "dan@example.com" }],
        subject: "Existing draft",
        textBody: "Saved earlier",
      });
    });

    expect(fieldValue("To")).toBe("Dan <dan@example.com>");
    expect(fieldValue("Subject")).toBe("Existing draft");
    expect(bodyValue()).toBe("Saved earlier");
  });

  it("re-seeds the fields when a genuinely different draft arrives from the agent", async () => {    useMail.getState().openComposer();
    render(<MailComposer />);

    fireEvent.change(screen.getByLabelText("To"), {
      target: { value: "typist@example.com" },
    });
    await flushAutosave();
    expect(fieldValue("To")).toBe("typist@example.com");

    act(() => {
      useMail.getState().applyDraftReadyEvent({
        accountId: "acc_1",
        draftEmailId: "M_agent",
        threadId: "T_agent",
        subject: "Re: Roadmap",
        to: [{ name: "Carol", email: "carol@example.com" }],
        cc: [],
        bcc: [],
        textBody: "Sounds good!",
        htmlBody: null,
        identityId: "id_1",
      });
    });

    expect(fieldValue("To")).toBe("Carol <carol@example.com>");
    expect(fieldValue("Subject")).toBe("Re: Roadmap");
    expect(bodyValue()).toBe("Sounds good!");
    expect(screen.getByTestId("mail-composer-agent-notice")).toBeTruthy();
  });
});

/**
 * REGRESSION: "Discard" and the X were BOTH `closeComposer`, and `closeComposer`
 * only clears local state. Because the composer autosaves, by the time a user
 * pressed Discard a complete draft — recipients and body — already lived in their
 * Fastmail Drafts folder, where this app would never show it again and where it
 * stays sendable. Discard now deletes the server draft; the X keeps it.
 *
 * Deleting is irreversible, so the destructive path is not a single unlabelled
 * click: with a saved draft behind it the button says "Discard draft", the first
 * press asks, and only the second press destroys.
 */
describe("MailComposer discard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      identities: [IDENTITY_1],
    });
    vi.mocked(mailDeleteDraft).mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  function savedComposer() {
    useMail.setState({
      composerDraft: {
        draftId: "M_saved",
        accountId: "acc_1",
        identityId: "id_1",
        inReplyTo: null,
        references: [],
        threadId: "T_saved",
        to: [{ name: null, email: "carol@example.com" }],
        cc: [],
        bcc: [],
        subject: "Saved earlier",
        textBody: "not sent",
        htmlBody: null,
        attachmentBlobIds: [],
      },
    });
  }

  it("deletes the server draft once the destructive step is confirmed", async () => {
    savedComposer();
    render(<MailComposer />);

    fireEvent.click(screen.getByTestId("mail-composer-discard"));
    // The confirm step: nothing is destroyed on the first press.
    expect(mailDeleteDraft).not.toHaveBeenCalled();
    expect(useMail.getState().composerDraft).not.toBeNull();

    await act(async () => {
      fireEvent.click(screen.getByTestId("mail-composer-discard"));
    });

    expect(mailDeleteDraft).toHaveBeenCalledTimes(1);
    expect(mailDeleteDraft).toHaveBeenCalledWith("acc_1", "M_saved");
    expect(useMail.getState().composerDraft).toBeNull();
  });

  it("does not call the delete wrapper for a composer that was never saved", async () => {
    useMail.getState().openComposer({ subject: "typed and abandoned" });
    render(<MailComposer />);

    // No server draft exists, so there is nothing to confirm away: one press,
    // and the copy does not even claim a draft is being discarded.
    expect(screen.getByTestId("mail-composer-discard").textContent).toBe("Discard");
    await act(async () => {
      fireEvent.click(screen.getByTestId("mail-composer-discard"));
    });

    expect(mailDeleteDraft).not.toHaveBeenCalled();
    expect(useMail.getState().composerDraft).toBeNull();
  });

  it("the X closes WITHOUT deleting the draft (close = keep)", () => {
    savedComposer();
    render(<MailComposer />);

    fireEvent.click(screen.getByLabelText("Close composer"));

    expect(mailDeleteDraft).not.toHaveBeenCalled();
    expect(useMail.getState().composerDraft).toBeNull();
  });

  it("floats in the bottom-right, supports minimize/restore and expand, uploads attachments, and formats text", async () => {
    vi.mocked(mailUploadAttachment).mockResolvedValue({
      blobId: "blob_up_1",
      name: "spec.pdf",
      mimeType: "application/pdf",
      size: 2048,
    });
    vi.mocked(mailSaveDraft).mockResolvedValue({
      draftEmailId: "M_att",
      threadId: "T_att",
      cleanupWarning: null,
    });

    useMail.getState().openComposer({ subject: "Design doc" });
    render(<MailComposer />);

    const section = screen.getByTestId("mail-composer");
    expect(section.className).toContain("fixed");
    expect(section.className).toContain("bottom-4");

    // Expand / restore
    fireEvent.click(screen.getByRole("button", { name: "Expand composer" }));
    expect(screen.getByTestId("mail-composer").className).toContain("inset-6");
    fireEvent.click(screen.getByRole("button", { name: "Restore composer size" }));
    expect(screen.getByTestId("mail-composer").className).toContain("bottom-4");

    // Minimize / restore
    fireEvent.click(screen.getByRole("button", { name: "Minimize composer" }));
    expect(screen.getByTestId("mail-composer").getAttribute("data-minimized")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Restore composer" }));
    expect(screen.getByTestId("mail-composer").getAttribute("data-minimized")).toBeNull();

    // Formatting toolbar (Bold)
    const body = screen.getByLabelText("Message") as HTMLTextAreaElement;
    fireEvent.change(body, { target: { value: "hello world" } });
    body.setSelectionRange(6, 11);
    fireEvent.click(screen.getByRole("button", { name: "Bold" }));
    expect(body.value).toBe("hello **world**");

    // Attach file via file input
    const file = new File(["pdf-bytes"], "spec.pdf", { type: "application/pdf" });
    Object.defineProperty(file, "arrayBuffer", {
      value: async () => new Uint8Array([1, 2, 3]).buffer,
    });
    const input = screen.getByTestId("mail-composer-file-input");
    await act(async () => {
      fireEvent.change(input, { target: { files: [file] } });
    });

    expect(mailUploadAttachment).toHaveBeenCalledWith(
      "acc_1",
      "spec.pdf",
      "application/pdf",
      [1, 2, 3],
    );
    expect(screen.getByText("spec.pdf")).toBeTruthy();
    expect(screen.getByText("2.0 KB")).toBeTruthy();

    // Remove attachment
    fireEvent.click(screen.getByRole("button", { name: "Remove attachment spec.pdf" }));
    expect(screen.queryByText("spec.pdf")).toBeNull();
  });

  it("auto-inserts default signature on new messages and above quoted replies, and skips existing server drafts", () => {
    useMail.setState({
      settings: {
        ...useMail.getState().settings!,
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
        signatures: [{ id: "sig_work", name: "Work", body: "Best,\nAlice" }],
        identitySignatureIds: { id_1: "sig_work" },
        threadMessageOrder: "oldestFirst",
      },
    });

    // Fresh new message gets the default signature.
    useMail.getState().openComposer({ accountId: "acc_1" });
    render(<MailComposer />);
    expect(bodyValue()).toBe("\n\n-- \nBest,\nAlice");
    expect(screen.getByTestId("mail-composer-signature-select")).toBeTruthy();

    // Fresh reply collapses the quoted original email behind Gmail's `•••`
    // toggle with the signature in the compose area, and expanding `•••` shows
    // the full signature + quoted reply inline.
    act(() => {
      useMail.getState().openComposer({
        accountId: "acc_1",
        inReplyTo: "<msg-1@example.com>",
        textBody: "\n\nOn Tue, Bob wrote:\n> Hello",
      });
    });
    expect(bodyValue()).toBe("\n\n-- \nBest,\nAlice");
    const quoteToggle = screen.getByTestId("mail-composer-quote-toggle");
    expect(quoteToggle).toBeTruthy();

    fireEvent.click(quoteToggle);
    expect(screen.queryByTestId("mail-composer-quote-toggle")).toBeNull();
    expect(bodyValue()).toBe(
      "\n\n-- \nBest,\nAlice\n\nOn Tue, Bob wrote:\n> Hello",
    );

    // Resuming an existing server draft leaves its body untouched.
    act(() => {
      useMail.getState().openComposer({
        accountId: "acc_1",
        draftId: "M_existing",
        textBody: "Already saved draft body",
      });
    });
    expect(bodyValue()).toBe("Already saved draft body");
  });
});
