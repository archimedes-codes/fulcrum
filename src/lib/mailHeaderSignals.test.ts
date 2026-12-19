import { describe, expect, it } from "vitest";
import type { MailMessage } from "./tauri";
import { authBadgeOf, headerMismatchSignals } from "./mailHeaderSignals";

function makeMessage(overrides: Partial<MailMessage> = {}): MailMessage {
  return {
    id: "m1",
    accountId: "acc_1",
    threadId: "t1",
    mailboxIds: ["mb_inbox"],
    from: [{ name: "Alice", email: "alice@example.com" }],
    to: [{ name: "Daniel", email: "daniel@fastmail.com" }],
    cc: [],
    bcc: [],
    replyTo: [],
    subject: "Hello",
    receivedAt: 1_700_000_000_000,
    sentAt: null,
    preview: "Hi",
    textBody: "Hi",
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

describe("mailHeaderSignals", () => {
  it("classifies auth badges by severity", () => {
    expect(authBadgeOf(null)).toBeNull();
    expect(
      authBadgeOf({ spf: "pass", dkim: "pass", dmarc: "pass", raw: "dmarc=pass" })
        ?.severity,
    ).toBe("pass");
    expect(
      authBadgeOf({
        spf: "none",
        dkim: "none",
        dmarc: "permerror",
        raw: "dmarc=permerror",
      })?.severity,
    ).toBe("warn");
    expect(
      authBadgeOf({ spf: "none", dkim: "none", dmarc: "none", raw: "" })
        ?.severity,
    ).toBe("neutral");
  });

  it("detects display-name email spoofing, Reply-To mismatch, smtp.mailfrom mismatch, and forwarded/Bcc recipients", () => {
    const msg = makeMessage({
      from: [{ name: "boss@company.com", email: "scammer@evil.test" }],
      to: [{ name: "root", email: "root@nox.local" }],
      replyTo: [{ name: null, email: "collect@other.test" }],
      authResults: {
        spf: "fail",
        dkim: "none",
        dmarc: "fail",
        raw: "mx.fastmail.com; spf=fail smtp.mailfrom=bounce@mailer.test; dmarc=fail",
      },
    });

    const signals = headerMismatchSignals(msg, "daniel@fastmail.com");
    const ids = signals.map((s) => s.id);
    expect(ids).toEqual([
      "display-name-email",
      "reply-to-mismatch",
      "mailfrom-mismatch",
      "forwarded-recipient",
    ]);
    expect(signals[0]?.severity).toBe("warn");
    expect(signals[1]?.severity).toBe("warn");
    expect(signals[2]?.label).toBe("Sent via mailer.test");
    expect(signals[3]?.label).toBe("Forwarded / Bcc");
  });

  it("emits no mismatch signals for a clean direct message", () => {
    const msg = makeMessage({
      authResults: {
        spf: "pass",
        dkim: "pass",
        dmarc: "pass",
        raw: "mx.fastmail.com; spf=pass smtp.mailfrom=alice@example.com; dkim=pass header.d=example.com; dmarc=pass",
      },
    });
    expect(headerMismatchSignals(msg, "daniel@fastmail.com")).toEqual([]);
  });
});
