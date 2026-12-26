import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import EmailSection from "./EmailSection";
import { resetStores } from "@/test/resetStores";
import { useMail } from "@/store/mail";
import { useModelCatalog } from "@/store/modelCatalog";
import type {
  MailAccount,
  MailSettings,
  ModelDto,
} from "@/lib/tauri";

beforeAll(() => {
  Element.prototype.scrollIntoView = vi.fn();
  Element.prototype.hasPointerCapture = vi.fn(() => false);
});

const DEFAULT_MAIL_SETTINGS: MailSettings = {
  undoSendSecs: 8,
  translationModel: null,
  syncDays: 90,
  maxBootstrapThreads: 500,
  blobCacheMb: 256,
  autoSuggestSpaces: false,
  notifyNewMail: true,
  markReadOnView: true,
  remoteImageAllowedDomains: [],
  previewActions: ["archive", "star", "markRead", "junk"],
  swipeRight: "archive",
  swipeLeft: "snooze",
  swipeLeftFull: "trash",
  swipeMouseEnabled: false,
  markReadMode: "immediately",
};

function makeAccount(overrides: Partial<MailAccount> = {}): MailAccount {
  return {
    id: "acc-1",
    provider: "fastmailJmap",
    authKind: "oauth",
    email: "alice@fastmail.com",
    displayName: "Alice",
    jmapAccountId: "u1234",
    status: "idle",
    lastError: null,
    lastSyncedAt: Date.UTC(2026, 4, 1, 12, 0, 0),
    credentialBackend: "os-keyring",
    ...overrides,
  };
}

function makeModel(provider: string, id: string): ModelDto {
  return {
    id,
    provider,
    contextWindow: 128_000,
    supportsThinking: false,
    thinkingLevels: [],
    supportsTools: true,
    selectable: true,
  };
}

beforeEach(() => {
  resetStores();
  useModelCatalog.setState({ models: [], loadStarted: true, loadedOk: true });
});

afterEach(() => {
  vi.restoreAllMocks();
  cleanup();
});

describe("EmailSection", () => {
  it("calls loadInitial on mount when loadedOnce is false, and skips it when already loaded", () => {
    const loadInitial = vi
      .spyOn(useMail.getState(), "loadInitial")
      .mockResolvedValue(undefined);

    render(<EmailSection />);
    expect(loadInitial).toHaveBeenCalledTimes(1);

    cleanup();
    loadInitial.mockClear();

    useMail.setState({ loadedOnce: true });
    render(<EmailSection />);
    expect(loadInitial).not.toHaveBeenCalled();
  });

  it("renders connected accounts with provider, auth method, sync status, last synced, and credential backend", () => {
    const oauthAccount = makeAccount({
      id: "acc-oauth",
      email: "alice@fastmail.com",
      authKind: "oauth",
      status: "idle",
      credentialBackend: "os-keyring",
    });
    const tokenAccount = makeAccount({
      id: "acc-token",
      email: "bob@fastmail.com",
      displayName: null,
      authKind: "apiToken",
      status: "error",
      lastError: "Token expired",
      lastSyncedAt: null,
      credentialBackend: "file-0600",
    });

    useMail.setState({
      loadedOnce: true,
      accounts: [oauthAccount, tokenAccount],
      settings: DEFAULT_MAIL_SETTINGS,
    });

    render(<EmailSection />);

    expect(screen.getByText("alice@fastmail.com")).toBeTruthy();
    expect(screen.getByText("bob@fastmail.com")).toBeTruthy();
    expect(screen.getAllByText("Fastmail").length).toBe(2);
    expect(screen.getByText("OAuth2")).toBeTruthy();
    expect(screen.getByText("API Token")).toBeTruthy();
    expect(screen.getByText("OS Keyring")).toBeTruthy();
    expect(screen.getByText("0600 file")).toBeTruthy();
    expect(screen.getByText("Token expired")).toBeTruthy();
    expect(screen.getByText(/Never synced/)).toBeTruthy();
  });

  it("triggers connectFastmailOAuth when clicking Connect Fastmail (OAuth)", () => {
    useMail.setState({ loadedOnce: true, settings: DEFAULT_MAIL_SETTINGS });
    const connectOAuth = vi
      .spyOn(useMail.getState(), "connectFastmailOAuth")
      .mockResolvedValue(null);

    render(<EmailSection />);
    fireEvent.click(
      screen.getByRole("button", { name: /Connect Fastmail \(OAuth\)/i }),
    );
    expect(connectOAuth).toHaveBeenCalledTimes(1);
  });

  it("expands API Token form with password input, calls connectApiToken, and clears input immediately after submit", async () => {
    useMail.setState({ loadedOnce: true, settings: DEFAULT_MAIL_SETTINGS });
    let resolveConnect!: (acc: MailAccount | null) => void;
    const connectToken = vi
      .spyOn(useMail.getState(), "connectApiToken")
      .mockImplementation(
        () =>
          new Promise<MailAccount | null>((resolve) => {
            resolveConnect = resolve;
          }),
      );

    render(<EmailSection />);
    expect(screen.queryByLabelText(/Fastmail API token/i)).toBeNull();

    fireEvent.click(
      screen.getByRole("button", { name: /Connect with API Token/i }),
    );
    const input = screen.getByLabelText(/Fastmail API token/i) as HTMLInputElement;
    expect(input.type).toBe("password");

    fireEvent.change(input, { target: { value: "fmu1-secret-token-123" } });
    expect(input.value).toBe("fmu1-secret-token-123");

    fireEvent.click(screen.getByRole("button", { name: /^Connect$/i }));
    expect(connectToken).toHaveBeenCalledWith("fmu1-secret-token-123");
    expect(input.value).toBe("");

    resolveConnect(makeAccount({ authKind: "apiToken" }));
    await waitFor(() => {
      expect(screen.queryByLabelText(/Fastmail API token/i)).toBeNull();
    });
  });

  it("calls syncNow and requires inline confirm before disconnectAccount", () => {
    const account = makeAccount({ id: "acc-42", email: "ops@fastmail.com" });
    useMail.setState({
      loadedOnce: true,
      accounts: [account],
      settings: DEFAULT_MAIL_SETTINGS,
    });
    const syncSpy = vi
      .spyOn(useMail.getState(), "syncNow")
      .mockResolvedValue(undefined);
    const disconnectSpy = vi
      .spyOn(useMail.getState(), "disconnectAccount")
      .mockResolvedValue(undefined);

    render(<EmailSection />);

    fireEvent.click(screen.getByRole("button", { name: /Sync now/i }));
    expect(syncSpy).toHaveBeenCalledWith("acc-42");

    fireEvent.click(screen.getByRole("button", { name: /^Disconnect$/i }));
    expect(disconnectSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /Cancel/i }));
    expect(disconnectSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /^Disconnect$/i }));
    fireEvent.click(
      screen.getByRole("button", { name: /Confirm disconnect/i }),
    );
    expect(disconnectSpy).toHaveBeenCalledWith("acc-42");
  });

  it("saves Undo Send delay and Translation model preferences and shows bootstrap sync summary", async () => {
    useMail.setState({
      loadedOnce: true,
      accounts: [],
      settings: DEFAULT_MAIL_SETTINGS,
    });
    useModelCatalog.setState({
      models: [
        makeModel("anthropic", "claude-sonnet-4"),
        makeModel("openai", "gpt-4o-mini"),
      ],
      loadStarted: true,
      loadedOk: true,
    });
    const saveSettings = vi
      .spyOn(useMail.getState(), "saveSettings")
      .mockResolvedValue(undefined);

    render(<EmailSection />);

    expect(
      screen.getByText("90 days / 500 threads · 256 MB attachment cache"),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("combobox", { name: "Undo Send delay" }));
    for (const label of ["0s", "5s", "8s", "15s", "30s"]) {
      expect(screen.getByRole("option", { name: label })).toBeTruthy();
    }
    fireEvent.click(screen.getByRole("option", { name: "15s" }));
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      undoSendSecs: 15,
    });

    fireEvent.click(screen.getByRole("combobox", { name: "Translation model" }));
    expect(
      screen.getByRole("option", { name: "Default session model" }),
    ).toBeTruthy();
    fireEvent.click(
      await screen.findByRole("option", { name: "openai/gpt-4o-mini" }),
    );
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      translationModel: "openai/gpt-4o-mini",
    });
  });

  it("resets translation model back to null when selecting Default session model", async () => {
    const customSettings: MailSettings = {
      ...DEFAULT_MAIL_SETTINGS,
      translationModel: "openai/gpt-4o-mini",
    };
    useMail.setState({
      loadedOnce: true,
      accounts: [],
      settings: customSettings,
    });
    useModelCatalog.setState({
      models: [makeModel("openai", "gpt-4o-mini")],
      loadStarted: true,
      loadedOk: true,
    });
    const saveSettings = vi
      .spyOn(useMail.getState(), "saveSettings")
      .mockResolvedValue(undefined);

    render(<EmailSection />);

    fireEvent.click(screen.getByRole("combobox", { name: "Translation model" }));
    fireEvent.click(
      await screen.findByRole("option", { name: "Default session model" }),
    );
    expect(saveSettings).toHaveBeenCalledWith({
      ...customSettings,
      translationModel: null,
    });
  });

  it("persists notification, auto-suggest, preview quick-action, and allowed remote-image domain settings", () => {
    useMail.setState({
      loadedOnce: true,
      accounts: [],
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        remoteImageAllowedDomains: ["github.com"],
      },
    });
    const saveSettings = vi
      .spyOn(useMail.getState(), "saveSettings")
      .mockResolvedValue(undefined);

    render(<EmailSection />);

    fireEvent.click(screen.getByRole("switch", { name: "New mail notifications" }));
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImageAllowedDomains: ["github.com"],
      notifyNewMail: false,
    });

    fireEvent.click(
      screen.getByRole("switch", { name: "Mark as read when viewed" }),
    );
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImageAllowedDomains: ["github.com"],
      markReadOnView: false,
    });

    fireEvent.click(screen.getByRole("switch", { name: "Auto-suggest Spaces" }));
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImageAllowedDomains: ["github.com"],
      autoSuggestSpaces: true,
    });

    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImageAllowedDomains: ["github.com"],
      previewActions: ["archive", "star", "markRead", "junk", "trash"],
    });

    fireEvent.click(
      screen.getByRole("button", { name: "Remove allowed domain github.com" }),
    );
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImageAllowedDomains: [],
    });
  });

  it("toggles the Junk quick action off and back on", () => {
    useMail.setState({
      loadedOnce: true,
      accounts: [],
      settings: { ...DEFAULT_MAIL_SETTINGS },
    });
    // The mock must mirror the real saveSettings' write-back (mail.ts: set({
    // settings }) only after the IPC save succeeds). Without it the store's
    // `settings` never changes, `effectiveSettings` stays stale, and the second
    // click would toggle from the same pre-click state — making the round-trip
    // below impossible. Do NOT delete the mock's body.
    const saveSettings = vi
      .spyOn(useMail.getState(), "saveSettings")
      .mockImplementation(async (settings: MailSettings) => {
        useMail.setState({ settings });
      });

    render(<EmailSection />);

    // Junk sits between Mark read and Trash in PREVIEW_ACTION_OPTIONS, so it is
    // saved in that order — `handleTogglePreviewAction` re-orders to the
    // catalog rather than to click order.
    fireEvent.click(screen.getByRole("button", { name: "Junk" }));
    expect(saveSettings).toHaveBeenCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      previewActions: ["archive", "star", "markRead"],
    });

    // Enable Trash too, so the round-trip below can prove junk returns to its
    // catalog slot rather than the end: with junk OFF, re-enabling it must land
    // BEFORE trash, whereas a naive `.push()` would save [..., "trash", "junk"].
    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    expect(saveSettings).toHaveBeenLastCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      previewActions: ["archive", "star", "markRead", "trash"],
    });

    // Toggled back on, Junk returns to its catalog slot and not to the end.
    fireEvent.click(screen.getByRole("button", { name: "Junk" }));
    expect(saveSettings).toHaveBeenLastCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      previewActions: ["archive", "star", "markRead", "junk", "trash"],
    });
  });
});
