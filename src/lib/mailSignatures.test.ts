import { describe, expect, it } from "vitest";
import type { MailIdentity, MailSettings } from "@/lib/tauri";
import { defaultMailSettings } from "@/store/mailDefaults";
import {
  buildAvailableSignatures,
  detectSignatureInBody,
  formatSignatureBlock,
  insertSignatureIntoBody,
  removeSignatureFromBody,
  replaceSignatureInBody,
  resolveDefaultSignatureForIdentity,
} from "./mailSignatures";

const ID_WITH_SYNCED: MailIdentity = {
  id: "id_1",
  accountId: "acc_1",
  name: "Alice",
  email: "alice@example.com",
  replyTo: [],
  textSignature: "Alice\nStaff Engineer",
  htmlSignature: "",
  mayDelete: false,
};

const ID_WITHOUT_SYNCED: MailIdentity = {
  id: "id_2",
  accountId: "acc_1",
  name: "Support",
  email: "support@example.com",
  replyTo: [],
  textSignature: "",
  htmlSignature: "",
  mayDelete: true,
};

describe("mailSignatures", () => {
  it("lists local signatures and non-empty synced identity signatures", () => {
    const settings: MailSettings = {
      ...defaultMailSettings(),
      signatures: [{ id: "sig_work", name: "Work", body: "Best,\nAlice" }],
    };

    const options = buildAvailableSignatures(settings, [
      ID_WITH_SYNCED,
      ID_WITHOUT_SYNCED,
    ]);
    expect(options.map((o) => o.id)).toEqual(["sig_work", "synced:id_1"]);
    expect(options[0].isSynced).toBe(false);
    expect(options[1].isSynced).toBe(true);
  });

  it("resolves per-identity defaults, falling back to synced signature unless explicitly disabled", () => {
    const settings: MailSettings = {
      ...defaultMailSettings(),
      signatures: [{ id: "sig_work", name: "Work", body: "Best,\nAlice" }],
      identitySignatureIds: {
        id_2: "sig_work",
      },
    };

    // Unmapped identity with synced textSignature falls back to synced.
    expect(
      resolveDefaultSignatureForIdentity("id_1", [ID_WITH_SYNCED], settings)
        ?.id,
    ).toBe("synced:id_1");

    // Mapped identity resolves to local named signature.
    expect(
      resolveDefaultSignatureForIdentity("id_2", [ID_WITHOUT_SYNCED], settings)
        ?.id,
    ).toBe("sig_work");

    // Explicitly disabled identity overrides synced signature.
    const disabledSettings: MailSettings = {
      ...settings,
      identitySignatureIds: { id_1: "" },
    };
    expect(
      resolveDefaultSignatureForIdentity(
        "id_1",
        [ID_WITH_SYNCED],
        disabledSettings,
      ),
    ).toBeNull();
  });

  it("formats signature block with RFC 3676 delimiter without duplicating it", () => {
    expect(formatSignatureBlock("Best,\nAlice")).toBe("-- \nBest,\nAlice");
    expect(formatSignatureBlock("-- \nBest,\nAlice")).toBe("-- \nBest,\nAlice");
    expect(formatSignatureBlock("--\nBest,\nAlice")).toBe("--\nBest,\nAlice");
  });

  it("inserts signature into empty new message and above quoted reply text", () => {
    const empty = insertSignatureIntoBody("", "Best,\nAlice");
    expect(empty.body).toBe("\n\n-- \nBest,\nAlice");
    expect(empty.appliedBlock).toBe("-- \nBest,\nAlice");

    const replyBody = "\n\nOn Tue, Alice wrote:\n> Hello there";
    const reply = insertSignatureIntoBody(replyBody, "Best,\nAlice");
    expect(reply.body).toBe(
      "\n\n-- \nBest,\nAlice\n\nOn Tue, Alice wrote:\n> Hello there",
    );
  });

  it("swaps and removes signatures without clobbering user text or quotes", () => {
    const initial = insertSignatureIntoBody(
      "Thanks!\n\nOn Tue, Bob wrote:\n> Can you send the doc?",
      "Best,\nAlice",
    );
    expect(initial.body).toBe(
      "Thanks!\n\n-- \nBest,\nAlice\n\nOn Tue, Bob wrote:\n> Can you send the doc?",
    );

    const swapped = replaceSignatureInBody(
      initial.body,
      initial.appliedBlock,
      "Cheers,\nSupport Team",
    );
    expect(swapped.body).toBe(
      "Thanks!\n\n-- \nCheers,\nSupport Team\n\nOn Tue, Bob wrote:\n> Can you send the doc?",
    );

    const removed = removeSignatureFromBody(swapped.body, swapped.appliedBlock);
    expect(removed).toBe(
      "Thanks!\n\nOn Tue, Bob wrote:\n> Can you send the doc?",
    );
  });

  it("preserves forwarded content when the editable signature was manually removed", () => {
    const forwarded =
      "FYI\n\n---------- Forwarded message ----------\nFrom: Alice\n\nHello\n\n-- \nBest,\nAlice";
    const block = "-- \nBest,\nAlice";

    // Removing when the editable copy is already gone leaves forwarded content untouched.
    expect(removeSignatureFromBody(forwarded, block)).toBe(forwarded);

    // Selecting another signature inserts above the forwarded block and leaves the forwarded signature intact.
    const replaced = replaceSignatureInBody(
      forwarded,
      block,
      "Cheers,\nSupport Team",
    );
    expect(replaced.body).toBe(
      "FYI\n\n-- \nCheers,\nSupport Team\n\n---------- Forwarded message ----------\nFrom: Alice\n\nHello\n\n-- \nBest,\nAlice",
    );
  });

  it("detects an active signature only in the editable region above forwarded/quoted text", () => {
    const settings: MailSettings = {
      ...defaultMailSettings(),
      signatures: [{ id: "sig_work", name: "Work", body: "Best,\nAlice" }],
    };
    const options = buildAvailableSignatures(settings, [ID_WITH_SYNCED]);

    const reopened = "Draft text\n\n-- \nBest,\nAlice";
    expect(detectSignatureInBody(reopened, options)).toEqual({
      id: "sig_work",
      appliedBlock: "-- \nBest,\nAlice",
    });

    const forwardedOnly =
      "FYI\n\n---------- Forwarded message ----------\nFrom: Alice\n\n-- \nBest,\nAlice";
    expect(detectSignatureInBody(forwardedOnly, options)).toBeNull();
  });
});
