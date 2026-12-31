import { PenLine } from "lucide-react";
import {
  NO_SIGNATURE_VALUE,
  type ResolvedSignatureOption,
} from "../../lib/mailSignatures";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";

interface MailSignaturePickerProps {
  options: readonly ResolvedSignatureOption[];
  activeSignatureId: string | null;
  onSelect: (signatureId: string | null) => void;
}

export function MailSignaturePicker({
  options,
  activeSignatureId,
  onSelect,
}: MailSignaturePickerProps) {
  if (options.length === 0) return null;

  const value =
    activeSignatureId && options.some((opt) => opt.id === activeSignatureId)
      ? activeSignatureId
      : NO_SIGNATURE_VALUE;

  return (
    <>
      <span
        aria-hidden="true"
        className="mx-1 h-4 w-px bg-m3-outline-variant"
      />
      <Select
        value={value}
        onValueChange={(next) =>
          onSelect(next === NO_SIGNATURE_VALUE ? null : next)
        }
      >
        <SelectTrigger
          aria-label="Signature"
          data-testid="mail-composer-signature-select"
          title="Choose signature"
          className="h-7 w-auto max-w-36 gap-1 border-0 bg-transparent px-2 text-ui-xs shadow-none focus-visible:ring-0"
        >
          <PenLine className="size-3.5 shrink-0 text-foreground-subtle" />
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={NO_SIGNATURE_VALUE}>No signature</SelectItem>
          {options.map((opt) => (
            <SelectItem key={opt.id} value={opt.id}>
              {opt.name}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </>
  );
}
