import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MailSettings } from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return { ...actual, mailSaveSettings: vi.fn() };
});

import { mailSaveSettings } from "@/lib/tauri";
import { defaultMailSettings } from "./mailDefaults";
import { saveMailSettings } from "./mailSettingsWrite";

const DEFAULT_SETTINGS: MailSettings = defaultMailSettings();

function deferred<T>() {
  const handle = { resolve: (_value: T): void => {} };
  const promise = new Promise<T>((resolve) => {
    handle.resolve = resolve;
  });
  return { promise, handle };
}

describe("mail settings writes", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(mailSaveSettings).mockResolvedValue(undefined);
  });

  it("serializes functional updates from the latest saved document", async () => {
    let settings: MailSettings | null = DEFAULT_SETTINGS;
    const firstSave = deferred<void>();
    vi.mocked(mailSaveSettings).mockImplementationOnce(() => firstSave.promise);
    const update = (accountId: string, identityId: string) => (current: MailSettings | null) => ({
      ...current!,
      defaultIdentityIds: { ...current!.defaultIdentityIds, [accountId]: identityId },
    });

    const first = saveMailSettings(update("acc_1", "id_1"), () => settings, (next) => { settings = next; }, vi.fn());
    const second = saveMailSettings(update("acc_2", "id_2"), () => settings, (next) => { settings = next; }, vi.fn());

    expect(mailSaveSettings).not.toHaveBeenCalled();
    await Promise.resolve();
    expect(mailSaveSettings).toHaveBeenCalledTimes(1);
    firstSave.handle.resolve();
    await Promise.all([first, second]);

    expect(mailSaveSettings).toHaveBeenNthCalledWith(2, {
      ...DEFAULT_SETTINGS,
      defaultIdentityIds: { acc_1: "id_1", acc_2: "id_2" },
    });
    expect(settings?.defaultIdentityIds).toEqual({ acc_1: "id_1", acc_2: "id_2" });
  });

  it("does not persist fallback defaults when settings failed to load", async () => {
    let settings: MailSettings | null = null;
    await saveMailSettings((current) => {
      expect(current).toBeNull();
      return null;
    }, () => settings, (next) => { settings = next; }, vi.fn());

    expect(mailSaveSettings).not.toHaveBeenCalled();
    expect(settings).toBeNull();
  });
});
