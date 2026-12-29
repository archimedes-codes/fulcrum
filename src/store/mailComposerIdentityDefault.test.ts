import { describe, expect, it } from "vitest";
import type { MailIdentity, MailSettings } from "@/lib/tauri";
import { defaultMailSettings } from "./mailDefaults";
import { resolveComposerIdentity } from "./mailComposerIdentityDefault";

const FIRST: MailIdentity = {
  id: "id_1",
  accountId: "acc_1",
  name: "Alice",
  email: "alice@fastmail.com",
  replyTo: [],
  textSignature: "",
  htmlSignature: "",
  mayDelete: false,
};

const SECOND: MailIdentity = {
  ...FIRST,
  id: "id_2",
  email: "alice.work@fastmail.com",
};

const OTHER_ACCOUNT: MailIdentity = {
  ...FIRST,
  id: "id_3",
  accountId: "acc_2",
};

const settings = (defaultIdentityIds?: Record<string, string>) =>
  ({
    ...defaultMailSettings(),
    ...(defaultIdentityIds === undefined
      ? { defaultIdentityIds: undefined }
      : { defaultIdentityIds }),
  }) as MailSettings;

describe("resolveComposerIdentity — persisted default sender", () => {
  it("uses the saved default for a new message in the active account", () => {
    expect(
      resolveComposerIdentity(
        undefined,
        "acc_1",
        [FIRST, SECOND],
        settings({ acc_1: "id_2" }),
        "acc_1",
      ),
    ).toBe("id_2");
  });

  it("falls back safely when the saved identity is missing or belongs to another account", () => {
    expect(
      resolveComposerIdentity(
        undefined,
        "acc_1",
        [FIRST, SECOND, OTHER_ACCOUNT],
        settings({ acc_1: "id_3" }),
        "acc_1",
      ),
    ).toBe("id_1");
  });

  it("preserves an explicit identity, including an explicit null", () => {
    expect(
      resolveComposerIdentity(
        { identityId: "id_2" },
        "acc_1",
        [FIRST, SECOND],
        settings({ acc_1: "id_1" }),
        "acc_1",
      ),
    ).toBe("id_2");
    expect(
      resolveComposerIdentity(
        { identityId: null },
        "acc_1",
        [FIRST, SECOND],
        settings({ acc_1: "id_2" }),
        "acc_1",
      ),
    ).toBeNull();
  });

  it("does not replace the legacy fallback for an existing draft or reply", () => {
    for (const draft of [{ draftId: "draft_1" }, { inReplyTo: "<m@example.com>" }]) {
      expect(
        resolveComposerIdentity(
          draft,
          "acc_1",
          [FIRST, SECOND],
          settings({ acc_1: "id_2" }),
          "acc_1",
        ),
      ).toBe("id_1");
    }
  });

  it("supports settings saved before defaultIdentityIds existed", () => {
    expect(
      resolveComposerIdentity(
        undefined,
        "acc_1",
        [FIRST, SECOND],
        settings(),
        "acc_1",
      ),
    ).toBe("id_1");
  });

  it("retains the legacy fallback for a non-active-account draft", () => {
    expect(
      resolveComposerIdentity(
        { accountId: "acc_2" },
        "acc_2",
        [FIRST, OTHER_ACCOUNT],
        settings({ acc_2: "id_3" }),
        "acc_1",
      ),
    ).toBe("id_1");
  });
});
