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
): Promise<boolean> {
  setError(null);
  const run = async (): Promise<boolean> => {
    try {
      const current = getSettings();
      const settings = typeof update === "function" ? update(current) : update;
      if (settings === null) return false;
      await mailSaveSettings(settings);
      setSettings(settings);
      return true;
    } catch (err) {
      setError(describeIpcError(err));
      return false;
    }
  };
  pending += 1;
  const task: Promise<boolean> =
    typeof update !== "function" && pending === 1
      ? run().finally(() => {
          pending -= 1;
        })
      : write.then(run).finally(() => {
          pending -= 1;
        });
  write = task.then(() => undefined);
  return task;
}
