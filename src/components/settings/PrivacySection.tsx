import type { ReactElement } from "react";
import { ShieldCheckIcon } from "lucide-react";

import type { AccessRule, AppSettings } from "@/lib/tauri";
import { SettingsDataRow, SettingsGroupCard } from "./primitives";
import PermissionsSection, { type RuleDraft } from "./PermissionsSection";
import SessionsSection from "./SessionsSection";

interface PrivacySectionProps {
  settings: AppSettings | null;
  dialog: RuleDraft | null;
  setDialog: (draft: RuleDraft | null) => void;
  shellSandboxAvailable: boolean;
  shellSandboxSupported: boolean;
  onSave: (patch: Partial<AppSettings>) => void;
  onSaveRule: (rule: AccessRule, replaces?: AccessRule) => void;
  onRemoveRule: (rule: AccessRule) => void;
}

export default function PrivacySection({
  settings,
  dialog,
  setDialog,
  shellSandboxAvailable,
  shellSandboxSupported,
  onSave,
  onSaveRule,
  onRemoveRule,
}: PrivacySectionProps): ReactElement {
  return (
    <div className="space-y-6">
      <div data-setting-id="privacy.safety-overview">
        <SettingsGroupCard>
          <SettingsDataRow>
            <div className="flex items-start gap-3">
              <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-full bg-m3-secondary-container text-m3-on-secondary-container">
                <ShieldCheckIcon className="size-4" />
              </div>
              <div className="min-w-0 space-y-1.5">
                <div className="m3-title-small-emph text-foreground">
                  How Fulcrum keeps mail safe
                </div>
                <p className="text-ui-sm leading-5 text-foreground-subtle">
                  The AI assistant can read, search, triage, and prepare drafts,
                  but it can never send email. Sending is always triggered
                  directly by you and backed by the local Undo Send outbox.
                </p>
                <p className="text-ui-sm leading-5 text-foreground-subtle">
                  OAuth tokens and API keys are stored in your OS keyring (with
                  a 0600 file fallback) and are never written into the local
                  mail database.
                </p>
              </div>
            </div>
          </SettingsDataRow>
        </SettingsGroupCard>
      </div>

      <div data-setting-id="privacy.sessions" className="space-y-2">
        <div className="px-0.5">
          <h2 className="m3-title-medium-emph text-foreground">
            AI session history
          </h2>
          <p className="mt-0.5 text-ui-sm text-foreground-subtle">
            Stored assistant sessions saved on disk.
          </p>
        </div>
        <SessionsSection />
      </div>

      <div data-setting-id="privacy.permissions" className="space-y-2">
        <div className="px-0.5">
          <h2 className="m3-title-medium-emph text-foreground">
            File &amp; shell permissions
          </h2>
          <p className="mt-0.5 text-ui-sm text-foreground-subtle">
            Filesystem access rules, command posture, and shell sandboxing.
          </p>
        </div>
        <PermissionsSection
          settings={settings}
          dialog={dialog}
          setDialog={setDialog}
          shellSandboxAvailable={shellSandboxAvailable}
          shellSandboxSupported={shellSandboxSupported}
          onSave={onSave}
          onSaveRule={onSaveRule}
          onRemoveRule={onRemoveRule}
        />
      </div>
    </div>
  );
}
