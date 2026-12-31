import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";

vi.mock("@/lib/tauri", async () => {
  const actual =
    await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    mailSaveSettings: vi.fn().mockResolvedValue(undefined),
  };
});

import { mailSaveSettings, type MailAccount, type MailIdentity } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailDefaults";
import { resetStores } from "@/test/resetStores";
import ComposingSection from "./ComposingSection";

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
  textSignature: "Alice\nSynced Signature",
  htmlSignature: "",
  mayDelete: false,
};

describe("ComposingSection signatures", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
    useMail.setState({
      loadedOnce: true,
      accounts: [ACCOUNT_1],
      activeAccountId: "acc_1",
      identities: [IDENTITY_1],
      settings: defaultMailSettings(),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("creates, edits, and deletes a named signature and shows synced identity signatures", async () => {
    render(<ComposingSection />);

    // Synced signature from Fastmail identity is visible.
    expect(screen.getByText("Synced")).toBeTruthy();
    expect(screen.getByText(/Synced Signature/)).toBeTruthy();

    // Create a new named signature.
    fireEvent.click(screen.getByTestId("composing-add-signature"));
    fireEvent.change(screen.getByTestId("signature-name-input"), {
      target: { value: "Work" },
    });
    fireEvent.change(screen.getByTestId("signature-body-input"), {
      target: { value: "Best,\nAlice" },
    });
    fireEvent.click(screen.getByTestId("signature-save-button"));

    await waitFor(() => {
      expect(mailSaveSettings).toHaveBeenCalled();
      expect(useMail.getState().settings?.signatures).toHaveLength(1);
    });
    const saved = useMail.getState().settings!;
    expect(saved.signatures[0].name).toBe("Work");
    expect(saved.signatures[0].body).toBe("Best,\nAlice");

    // Edit the signature.
    fireEvent.click(screen.getByRole("button", { name: "Edit Work" }));
    fireEvent.change(screen.getByTestId("signature-body-input"), {
      target: { value: "Regards,\nAlice" },
    });
    fireEvent.click(screen.getByTestId("signature-save-button"));
    await waitFor(() => {
      expect(useMail.getState().settings!.signatures[0].body).toBe(
        "Regards,\nAlice",
      );
    });

    // Delete the signature.
    fireEvent.click(screen.getByRole("button", { name: "Delete Work" }));
    await waitFor(() => {
      expect(useMail.getState().settings!.signatures).toHaveLength(0);
    });
  });

  it("keeps the signature editor open with draft text intact when save fails", async () => {
    vi.mocked(mailSaveSettings).mockRejectedValueOnce(new Error("disk full"));
    render(<ComposingSection />);

    fireEvent.click(screen.getByTestId("composing-add-signature"));
    fireEvent.change(screen.getByTestId("signature-name-input"), {
      target: { value: "Work" },
    });
    fireEvent.change(screen.getByTestId("signature-body-input"), {
      target: { value: "Unsaved draft body" },
    });
    fireEvent.click(screen.getByTestId("signature-save-button"));

    await waitFor(() => {
      expect(mailSaveSettings).toHaveBeenCalledTimes(1);
    });

    // Editor stays open and preserves user input for retry.
    expect(
      (screen.getByTestId("signature-name-input") as HTMLInputElement).value,
    ).toBe("Work");
    expect(
      (screen.getByTestId("signature-body-input") as HTMLTextAreaElement).value,
    ).toBe("Unsaved draft body");
  });
});
