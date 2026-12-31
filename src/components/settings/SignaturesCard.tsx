import { useState, type ReactElement } from "react";
import { Pencil, Plus, Trash2 } from "lucide-react";

import type { MailIdentity, MailSettings, MailSignature } from "@/lib/tauri";
import {
  generateSignatureId,
  SYNCED_SIGNATURE_PREFIX,
} from "@/lib/mailSignatures";
import { MutedCaption } from "@/components/MutedCaption";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
} from "./primitives";

interface SignaturesCardProps {
  settings: MailSettings | null;
  effectiveSettings: MailSettings;
  identities: readonly MailIdentity[];
  onSaveSettings: (
    updater: (current: MailSettings | null) => MailSettings | null,
  ) => Promise<boolean>;
}

export function SignaturesCard({
  settings,
  effectiveSettings,
  identities,
  onSaveSettings,
}: SignaturesCardProps): ReactElement {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftName, setDraftName] = useState("");
  const [draftBody, setDraftBody] = useState("");
  const [importingIdentityId, setImportingIdentityId] = useState<string | null>(
    null,
  );
  const [saving, setSaving] = useState(false);

  const signatures = effectiveSettings.signatures ?? [];
  const syncedIdentities = identities.filter(
    (id) => id.textSignature.trim().length > 0,
  );

  const startCreate = () => {
    setEditingId("__new__");
    setImportingIdentityId(null);
    setDraftName("");
    setDraftBody("");
  };

  const startEdit = (sig: MailSignature) => {
    setEditingId(sig.id);
    setImportingIdentityId(null);
    setDraftName(sig.name);
    setDraftBody(sig.body);
  };

  const startImportSynced = (identity: MailIdentity) => {
    setEditingId("__new__");
    setImportingIdentityId(identity.id);
    setDraftName(identity.name || identity.email);
    setDraftBody(identity.textSignature.trim());
  };

  const cancelEdit = () => {
    setEditingId(null);
    setImportingIdentityId(null);
    setDraftName("");
    setDraftBody("");
  };

  const handleSaveSignature = async () => {
    const name = draftName.trim();
    const body = draftBody.trim();
    if (!name || !body || settings === null || saving) return;

    setSaving(true);
    let saved = false;
    try {
      if (editingId === "__new__") {
        const id = generateSignatureId();
        const targetIdentityId = importingIdentityId;
        saved = await onSaveSettings((current) => {
          if (current === null) return null;
          const nextIdentityMap = { ...(current.identitySignatureIds ?? {}) };
          if (targetIdentityId) {
            nextIdentityMap[targetIdentityId] = id;
          }
          return {
            ...current,
            signatures: [...(current.signatures ?? []), { id, name, body }],
            identitySignatureIds: nextIdentityMap,
          };
        });
      } else if (editingId) {
        const targetId = editingId;
        saved = await onSaveSettings((current) => {
          if (current === null) return null;
          return {
            ...current,
            signatures: (current.signatures ?? []).map((sig) =>
              sig.id === targetId ? { ...sig, name, body } : sig,
            ),
          };
        });
      }
    } finally {
      setSaving(false);
    }

    if (saved) {
      cancelEdit();
    }
  };

  const handleDeleteSignature = async (signatureId: string) => {
    if (settings === null) return;
    const saved = await onSaveSettings((current) => {
      if (current === null) return null;
      const nextMap: Record<string, string> = {};
      for (const [identId, mappedSigId] of Object.entries(
        current.identitySignatureIds ?? {},
      )) {
        if (mappedSigId !== signatureId) {
          nextMap[identId] = mappedSigId;
        }
      }
      return {
        ...current,
        signatures: (current.signatures ?? []).filter(
          (sig) => sig.id !== signatureId,
        ),
        identitySignatureIds: nextMap,
      };
    });
    if (saved && editingId === signatureId) {
      cancelEdit();
    }
  };

  return (
    <div data-setting-id="composing.signatures">
      <SettingsGroupCard>
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border px-5 py-3.5">
          <div>
            <div className="m3-title-small-emph text-foreground">
              Signatures
            </div>
            <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
              Create named signatures and assign defaults per sender identity
              above, or switch signatures while composing.
            </div>
          </div>
          <Button
            type="button"
            variant="outline"
            size="xs"
            disabled={settings === null || editingId !== null}
            data-testid="composing-add-signature"
            onClick={startCreate}
          >
            <Plus className="size-3.5" />
            New signature
          </Button>
        </div>

        {editingId !== null ? (
          <SettingsDataRow settingId="composing.signature.editor">
            <div className="space-y-3">
              <div className="space-y-1">
                <label
                  htmlFor="signature-name-input"
                  className="text-ui-xs font-medium text-foreground-subtle"
                >
                  Name
                </label>
                <Input
                  id="signature-name-input"
                  data-testid="signature-name-input"
                  placeholder="e.g. Work, Personal, Short"
                  value={draftName}
                  onChange={(e) => setDraftName(e.target.value)}
                />
              </div>
              <div className="space-y-1">
                <label
                  htmlFor="signature-body-input"
                  className="text-ui-xs font-medium text-foreground-subtle"
                >
                  Signature text
                </label>
                <Textarea
                  id="signature-body-input"
                  data-testid="signature-body-input"
                  placeholder={"Best,\nYour Name"}
                  rows={4}
                  value={draftBody}
                  onChange={(e) => setDraftBody(e.target.value)}
                />
              </div>
              <div className="flex items-center justify-end gap-2">
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  onClick={cancelEdit}
                >
                  Cancel
                </Button>
                <Button
                  type="button"
                  size="xs"
                  data-testid="signature-save-button"
                  disabled={
                    settings === null ||
                    saving ||
                    draftName.trim().length === 0 ||
                    draftBody.trim().length === 0
                  }
                  onClick={() => void handleSaveSignature()}
                >
                  Save signature
                </Button>
              </div>
            </div>
          </SettingsDataRow>
        ) : null}

        {signatures.length === 0 &&
        syncedIdentities.length === 0 &&
        editingId === null ? (
          <SettingsDataRow>
            <MutedCaption as="p">
              No signatures yet. Create a signature to automatically append it
              to new messages and replies.
            </MutedCaption>
          </SettingsDataRow>
        ) : null}

        {signatures.map((sig) => (
          <SettingsDataRow
            key={sig.id}
            settingId={`composing.signature.${sig.id}`}
          >
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0 flex-1">
                <div className="truncate text-ui-base font-medium text-foreground">
                  {sig.name}
                </div>
                <div className="mt-0.5 line-clamp-2 whitespace-pre-wrap text-ui-sm text-foreground-subtle">
                  {sig.body}
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  disabled={settings === null}
                  aria-label={`Edit ${sig.name}`}
                  onClick={() => startEdit(sig)}
                >
                  <Pencil className="size-3.5" />
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  disabled={settings === null}
                  aria-label={`Delete ${sig.name}`}
                  onClick={() => void handleDeleteSignature(sig.id)}
                >
                  <Trash2 className="size-3.5" />
                </Button>
              </div>
            </div>
          </SettingsDataRow>
        ))}

        {syncedIdentities.map((identity) => (
          <SettingsDataRow
            key={`${SYNCED_SIGNATURE_PREFIX}${identity.id}`}
            settingId={`composing.signature.synced.${identity.id}`}
          >
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate text-ui-base font-medium text-foreground">
                    {identity.name || identity.email}
                  </span>
                  <SettingsBadge>Synced</SettingsBadge>
                </div>
                <div className="mt-0.5 line-clamp-2 whitespace-pre-wrap text-ui-sm text-foreground-subtle">
                  {identity.textSignature.trim()}
                </div>
              </div>
              <Button
                type="button"
                variant="outline"
                size="xs"
                disabled={settings === null || editingId !== null}
                onClick={() => startImportSynced(identity)}
              >
                Customize
              </Button>
            </div>
          </SettingsDataRow>
        ))}
      </SettingsGroupCard>
    </div>
  );
}
