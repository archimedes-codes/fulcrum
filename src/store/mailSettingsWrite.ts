import { mailSaveSettings, type MailSettings } from "@/lib/tauri";
import { describeIpcError } from "@/lib/ipcError";

export type MailSettingsUpdate =
  | MailSettings
  | ((current: MailSettings | null) => MailSettings | null);

let write = Promise.resolve();
let pending = 0;

/**
 * Serialize whole-document mail settings writes. Functional updates read the
 * latest saved document when they run; object-form writes retain their immediate
 * behavior when no write is pending.
 */
export async function saveMailSettings(
  update: MailSettingsUpdate,
  getSettings: () => MailSettings | null,
  setSettings: (settings: MailSettings) => void,
  setError: (error: string | null) => void,
): Promise<void> {
  setError(null);
  const run = async () => {
    try {
      const current = getSettings();
      const settings = typeof update === "function" ? update(current) : update;
      if (settings === null) return;
      await mailSaveSettings(settings);
      setSettings(settings);
    } catch (err) {
      setError(describeIpcError(err));
    }
  };
  pending += 1;
  if (typeof update !== "function" && pending === 1) {
    write = run().finally(() => {
      pending -= 1;
    });
  } else {
    write = write.then(run).finally(() => {
      pending -= 1;
    });
  }
  await write;
}
