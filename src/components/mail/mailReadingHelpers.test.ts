import { describe, expect, it } from "vitest";
import type { MailMessage } from "@/lib/tauri";
import {
  extractMessagePlainText,
  resolveReplyRecipients,
} from "./mailReadingHelpers";

function makeMessage(overrides: Partial<MailMessage> = {}): MailMessage {
  return {
    id: "m1",
    accountId: "acc1",
    threadId: "t1",
    mailboxIds: ["mb_inbox"],
    from: [{ name: "Bob", email: "bob@example.com" }],
    to: [{ name: "Alice", email: "alice@example.com" }],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: "Hello",
    sentAt: 1_700_000_000_000,
    receivedAt: 1_700_000_000_000,
    preview: "fallback preview",
    textBody: null,
    htmlBodySanitized: null,
    hasRemoteImages: false,
    isSeen: true,
    isFlagged: false,
    isDraft: false,
    isJunk: false,
    smartCategory: "people",
    authResults: null,
    listUnsubscribe: null,
    messageId: null,
    inReplyTo: [],
    references: [],
    attachments: [],
    ...overrides,
  };
}

describe("mailReadingHelpers", () => {
  it("decodes HTML entities in a single pass without double-decoding", () => {
    const msg = makeMessage({
      htmlBodySanitized: "<p>Use &amp;lt;tag&amp;gt; &amp; &quot;quotes&quot;</p>",
    });
    expect(extractMessagePlainText(msg)).toBe('Use &lt;tag&gt; & "quotes"');
  });

  it("addresses original non-self recipients when replying to a self-sent message", () => {
    const ownEmails = new Set(["alice@example.com"]);
    const selfSent = makeMessage({
      from: [{ name: "Alice", email: "alice@example.com" }],
      to: [{ name: "Bob", email: "bob@example.com" }],
      cc: [
        { name: "Alice", email: "alice@example.com" },
        { name: "Carol", email: "carol@example.com" },
      ],
    });

    const reply = resolveReplyRecipients(selfSent, ownEmails, false);
    expect(reply.to.map((a) => a.email)).toEqual(["bob@example.com"]);
    expect(reply.cc).toEqual([]);

    const replyAll = resolveReplyRecipients(selfSent, ownEmails, true);
    expect(replyAll.to.map((a) => a.email)).toEqual(["bob@example.com"]);
    expect(replyAll.cc.map((a) => a.email)).toEqual(["carol@example.com"]);
  });
});
