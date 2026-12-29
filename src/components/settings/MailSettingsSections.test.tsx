import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";

import AccountsSection, { DEFAULT_MAIL_SETTINGS } from "./AccountsSection";
import ReadingSection from "./ReadingSection";
import ComposingSection from "./ComposingSection";
import NotificationsSection from "./NotificationsSection";
import GeneralSection from "./GeneralSection";
import AppearanceSection from "./AppearanceSection";
import ShortcutsSection from "./ShortcutsSection";
import UpdateSection from "./UpdateSection";
import { useMail } from "@/store/mail";
import { useModelCatalog } from "@/store/modelCatalog";
import { alertSoundUrl, playAlertCue } from "@/lib/alertSound";
import { makeSettings } from "@/test/fixtures/settings";
import type { MailAccount, MailIdentity, MailSettings } from "@/lib/tauri";

vi.mock("@/lib/alertSound", async () => {
  const actual = await vi.importActual<typeof import("@/lib/alertSound")>(
    "@/lib/alertSound",
  );
  return { ...actual, playAlertCue: vi.fn() };
});

vi.mock("@/lib/version", () => ({
  getAppInfo: vi
    .fn()
    .mockResolvedValue({ version: "0.3.1", platform: "linux" }),
}));

function makeAccount(overrides: Partial<MailAccount> = {}): MailAccount {
  return {
    id: "acc-1",
    provider: "fastmailJmap",
    authKind: "oauth",
    email: "alice@fastmail.com",
    displayName: "Alice",
    jmapAccountId: "u1",
    status: "idle",
    lastError: null,
    lastSyncedAt: 1_700_000_000_000,
    credentialBackend: "os-keyring",
    ...overrides,
  };
}

function makeIdentity(overrides: Partial<MailIdentity> = {}): MailIdentity {
  return {
    id: "id-1",
    accountId: "acc-1",
    name: "Alice Example",
    email: "alice@fastmail.com",
    replyTo: [],
    textSignature: "",
    htmlSignature: "",
    mayDelete: false,
    ...overrides,
  };
}

function seedMail(overrides: {
  accounts?: MailAccount[];
  identities?: MailIdentity[];
  settings?: MailSettings | null;
} = {}) {
  const saveSettings = vi.fn().mockResolvedValue(undefined);
  const connectFastmailOAuth = vi.fn().mockResolvedValue(null);
  const connectApiToken = vi.fn().mockResolvedValue(null);
  const disconnectAccount = vi.fn().mockResolvedValue(undefined);
  const syncNow = vi.fn().mockResolvedValue(undefined);
  useMail.setState({
    ...useMail.getInitialState(),
    loadedOnce: true,
    accounts: overrides.accounts ?? [],
    identities: overrides.identities ?? [],
    settings: overrides.settings === undefined
      ? { ...DEFAULT_MAIL_SETTINGS }
      : overrides.settings,
    loadInitial: vi.fn().mockResolvedValue(undefined),
    saveSettings,
    connectFastmailOAuth,
    connectApiToken,
    disconnectAccount,
    syncNow,
  });
  return {
    saveSettings,
    connectFastmailOAuth,
    connectApiToken,
    disconnectAccount,
    syncNow,
  };
}

beforeEach(() => {
  seedMail();
  useModelCatalog.setState({ models: [], loadStarted: true, loadedOk: true });
  vi.mocked(playAlertCue).mockClear();
});

afterEach(() => {
  cleanup();
});

describe("AccountsSection", () => {
  it("renders connected accounts, triggers Sync now, and confirms Disconnect inline", () => {
    const { syncNow, disconnectAccount } = seedMail({
      accounts: [makeAccount()],
    });
    render(<AccountsSection />);

    expect(screen.getByText("alice@fastmail.com")).toBeTruthy();
    expect(screen.getByText("OS Keyring")).toBeTruthy();
    expect(
      screen.getByRole("combobox", { name: "Sync history window" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("combobox", { name: "Max synced threads" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("combobox", { name: "Attachment cache limit" }),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Sync now" }));
    expect(syncNow).toHaveBeenCalledWith("acc-1");

    fireEvent.click(screen.getByRole("button", { name: "Disconnect" }));
    expect(disconnectAccount).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Confirm disconnect" }));
    expect(disconnectAccount).toHaveBeenCalledWith("acc-1");
  });

  it("clears the API token input immediately on submit", () => {
    const { connectApiToken } = seedMail();
    render(<AccountsSection />);
    fireEvent.click(
      screen.getByRole("button", { name: "Connect with API Token" }),
    );
    const input = screen.getByLabelText("Fastmail API token") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "fmu1-secret-token" } });
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    expect(connectApiToken).toHaveBeenCalledWith("fmu1-secret-token");
    expect(input.value).toBe("");
  });
});

describe("ReadingSection", () => {
  it("saves both markReadMode and markReadOnView for 3-way Mark as read", () => {
    const { saveSettings } = seedMail();
    render(<ReadingSection />);

    const trigger = screen.getByRole("combobox", { name: "Mark as read" });
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("option", { name: "Manually" }));
    expect(saveSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({
        markReadMode: "manually",
        markReadOnView: false,
      }),
    );

    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("option", { name: "After 2 seconds" }));
    expect(saveSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({
        markReadMode: "after2s",
        markReadOnView: true,
      }),
    );
  });

  it("preserves Translation model selector backed by useModelCatalog", () => {
    const { saveSettings } = seedMail();
    useModelCatalog.setState({
      models: [
        {
          id: "gpt-4o-mini",
          provider: "openai",
          contextWindow: 128000,
          supportsThinking: false,
          thinkingLevels: [],
          supportsTools: true,
          selectable: true,
        },
      ],
      loadStarted: true,
      loadedOk: true,
    });
    render(<ReadingSection />);
    fireEvent.click(screen.getByRole("combobox", { name: "Translation model" }));
    fireEvent.click(screen.getByRole("option", { name: "openai/gpt-4o-mini" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ translationModel: "openai/gpt-4o-mini" }),
    );
  });

  it("loads remote images off by default, renders stored-on, and saves on/off preserving other settings", () => {
    // Default-off: switch renders unchecked.
    const { saveSettings } = seedMail();
    render(<ReadingSection />);
    const switchEl = screen.getByRole("switch", {
      name: "Load remote images by default",
    });
    expect(switchEl.getAttribute("aria-checked")).toBe("false");

    // Toggling on saves true while preserving the rest of the settings object.
    fireEvent.click(switchEl);
    expect(saveSettings).toHaveBeenLastCalledWith({
      ...DEFAULT_MAIL_SETTINGS,
      remoteImagesEnabledByDefault: true,
    });
    cleanup();

    // Stored-on: switch renders checked; toggling off saves false.
    const customSettings = {
      ...DEFAULT_MAIL_SETTINGS,
      remoteImagesEnabledByDefault: true,
      markReadMode: "manually" as const,
      translationModel: "openai/gpt-4o-mini",
    };
    const { saveSettings: saveSettings2 } = seedMail({
      settings: customSettings,
    });
    render(<ReadingSection />);
    const switchEl2 = screen.getByRole("switch", {
      name: "Load remote images by default",
    });
    expect(switchEl2.getAttribute("aria-checked")).toBe("true");

    fireEvent.click(switchEl2);
    expect(saveSettings2).toHaveBeenLastCalledWith({
      ...customSettings,
      remoteImagesEnabledByDefault: false,
    });
  });

  it("removes allowed remote-image domains", () => {
    const { saveSettings } = seedMail({
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        remoteImageAllowedDomains: ["example.com", "news.org"],
      },
    });
    render(<ReadingSection />);
    fireEvent.click(
      screen.getByRole("button", { name: "Remove allowed domain example.com" }),
    );
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ remoteImageAllowedDomains: ["news.org"] }),
    );
  });
});

describe("ComposingSection", () => {
  it("saves Undo Send delay and lists synced sender identities", () => {
    const { saveSettings } = seedMail({
      identities: [
        makeIdentity({ id: "id-1", name: "Alice", email: "alice@fastmail.com" }),
        makeIdentity({
          id: "id-2",
          name: "Alice Work",
          email: "work@fastmail.com",
        }),
      ],
    });
    render(<ComposingSection />);

    expect(screen.getByText("alice@fastmail.com")).toBeTruthy();
    expect(screen.getByText("work@fastmail.com")).toBeTruthy();
    expect(screen.getAllByText("Make default")).toHaveLength(1);
    expect(screen.getByText("Default").closest("[data-setting-id]")?.getAttribute("data-setting-id"))
      .toBe("composing.identity.id-1");

    fireEvent.click(screen.getByRole("combobox", { name: "Undo Send delay" }));
    fireEvent.click(screen.getByRole("option", { name: "15s" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ undoSendSecs: 15 }),
    );
  });

  it("saves the chosen default sender per account", () => {
    const { saveSettings } = seedMail({
      identities: [
        makeIdentity({ id: "id-1", name: "Alice", email: "alice@fastmail.com" }),
        makeIdentity({
          id: "id-2",
          name: "Alice Work",
          email: "work@fastmail.com",
        }),
      ],
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        defaultIdentityIds: { "acc-2": "other-id" },
      },
    });
    render(<ComposingSection />);

    fireEvent.click(
      screen.getByRole("button", { name: "Make work@fastmail.com default" }),
    );

    const update = vi.mocked(saveSettings).mock.calls[0]![0];
    expect(typeof update).toBe("function");
    if (typeof update === "function") {
      expect(
        update({
          ...DEFAULT_MAIL_SETTINGS,
          defaultIdentityIds: { "acc-2": "other-id" },
        }),
      ).toEqual(
        expect.objectContaining({
          defaultIdentityIds: { "acc-2": "other-id", "acc-1": "id-2" },
        }),
      );
    }
  });

  it("does not offer Make default when settings failed to load", () => {
    seedMail({
      identities: [
        makeIdentity({ id: "id-1", name: "Alice", email: "alice@fastmail.com" }),
        makeIdentity({
          id: "id-2",
          name: "Alice Work",
          email: "work@fastmail.com",
        }),
      ],
      settings: null,
    });
    render(<ComposingSection />);

    const button = screen.getByRole("button", {
      name: "Make work@fastmail.com default",
    });
    expect(button).toHaveProperty("disabled", true);
  });

  it("marks only the saved default sender instead of the first synced identity", () => {
    seedMail({
      identities: [
        makeIdentity({ id: "id-1", name: "Alice", email: "alice@fastmail.com" }),
        makeIdentity({
          id: "id-2",
          name: "Alice Work",
          email: "work@fastmail.com",
        }),
      ],
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        defaultIdentityIds: { "acc-1": "id-2" },
      } as MailSettings,
    });
    render(<ComposingSection />);

    expect(screen.getAllByText("Default")).toHaveLength(1);
    const defaultBadge = screen.getByText("Default");
    const identityRow = defaultBadge.closest("[data-setting-id]");
    expect(identityRow).not.toBeNull();
    expect(within(identityRow as HTMLElement).getByText("work@fastmail.com")).toBeTruthy();
  });
});

describe("NotificationsSection", () => {
  it("toggles New mail notifications and previews Alert sound", () => {
    const { saveSettings } = seedMail();
    const onSave = vi.fn();
    render(
      <NotificationsSection
        settings={makeSettings({ attentionAlertSound: "alert" })}
        onSave={onSave}
      />,
    );

    fireEvent.click(
      screen.getByRole("switch", { name: "New mail notifications" }),
    );
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ notifyNewMail: false }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Play preview" }));
    expect(playAlertCue).toHaveBeenCalledWith("alert");
    expect(onSave).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("combobox", { name: "Alert sound" }));
    fireEvent.click(screen.getByRole("option", { name: "Chime" }));
    expect(onSave).toHaveBeenCalledWith({ attentionAlertSound: "chime" });
    expect(playAlertCue).toHaveBeenCalledWith("chime");
  });

  it("disables Preview for silent presets", () => {
    for (const sound of ["none", "system", "unknown-id"]) {
      expect(alertSoundUrl(sound)).toBeUndefined();
      render(
        <NotificationsSection
          settings={makeSettings({ attentionAlertSound: sound })}
          onSave={vi.fn()}
        />,
      );
      const btn = screen.getByRole("button", { name: "No sound to preview" });
      expect(btn.hasAttribute("disabled")).toBe(true);
      cleanup();
    }
  });

  it("toggles notification action buttons in canonical order and disables them when notifications are off", () => {
    const { saveSettings } = seedMail({
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        notifyNewMail: true,
        notificationActions: ["archive", "markRead"],
      },
    });
    render(
      <NotificationsSection settings={makeSettings()} onSave={vi.fn()} />,
    );

    const archiveBtn = screen.getByRole("button", { name: "Archive" });
    const starBtn = screen.getByRole("button", { name: "Star" });
    expect(archiveBtn.getAttribute("aria-pressed")).toBe("true");
    expect(starBtn.getAttribute("aria-pressed")).toBe("false");

    // Enabling Star appends in canonical order.
    fireEvent.click(starBtn);
    expect(saveSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({
        notificationActions: ["archive", "markRead", "star"],
      }),
    );

    // Disabling Archive removes it while preserving canonical order.
    fireEvent.click(archiveBtn);
    expect(saveSettings).toHaveBeenLastCalledWith(
      expect.objectContaining({
        notificationActions: ["markRead"],
      }),
    );

    cleanup();
    seedMail({
      settings: {
        ...DEFAULT_MAIL_SETTINGS,
        notifyNewMail: false,
      },
    });
    render(
      <NotificationsSection settings={makeSettings()} onSave={vi.fn()} />,
    );
    expect(
      screen.getByRole("button", { name: "Archive" }).hasAttribute("disabled"),
    ).toBe(true);
  });
});

describe("GeneralSection — Swipe actions & mail-first onboarding copy", () => {
  it("updates swipe actions and mouse drag swipe in MailSettings", () => {
    const { saveSettings } = seedMail();
    render(
      <GeneralSection
        settings={makeSettings()}
        onSave={vi.fn()}
        onRunOnboarding={vi.fn()}
      />,
    );

    fireEvent.click(screen.getByRole("combobox", { name: "Swipe right" }));
    fireEvent.click(screen.getByRole("option", { name: "Star" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ swipeRight: "star" }),
    );

    fireEvent.click(screen.getByRole("switch", { name: "Mouse drag swipe" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ swipeMouseEnabled: true }),
    );

    // Mail-first onboarding copy (zero Space/workflow/skills wording)
    expect(screen.queryByText(/open a space/i)).toBeNull();
    expect(screen.queryByText(/starter skills/i)).toBeNull();
  });
});

describe("AppearanceSection — Thread list quick actions", () => {
  it("toggles quick action buttons in MailSettings", () => {
    const { saveSettings } = seedMail();
    render(<AppearanceSection settings={makeSettings()} onSave={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        previewActions: ["archive", "star", "markRead", "junk", "trash"],
      }),
    );
  });
});

describe("ShortcutsSection & UpdateSection diagnostics", () => {
  it("renders Mail triage, Composer, and App shortcut groups", () => {
    render(<ShortcutsSection />);
    expect(screen.getByText("Mail triage")).toBeTruthy();
    expect(screen.getByText("Composer")).toBeTruthy();
    expect(screen.getByText("App")).toBeTruthy();
    expect(
      screen.getByText("Archive / restore / Not junk (context-sensitive)"),
    ).toBeTruthy();
  });

  it("copies redacted diagnostics JSON to clipboard with confirmation", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(<UpdateSection />);
    await screen.findByText(/0\.3\.1 · Platform: linux/);

    fireEvent.click(screen.getByRole("button", { name: "Copy diagnostics" }));
    expect(writeText).toHaveBeenCalledTimes(1);
    const copied = JSON.parse(writeText.mock.calls[0]![0] as string);
    expect(copied).toEqual(
      expect.objectContaining({
        app: "Fulcrum",
        version: "0.3.1",
        platform: "linux",
      }),
    );
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
  });
});
