import { useEffect, useState } from "react";
import { Check, Loader2, Sparkles } from "lucide-react";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailSuggestClassificationRules,
  type RuleSuggestion,
  type SmartCategory,
} from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { useMailSmartViews } from "@/store/mailSmartViews";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "../ui/dialog";

const CATEGORY_LABELS: Record<SmartCategory, string> = {
  people: "Direct",
  notifications: "Notifications",
  newsletters: "Newsletters",
  invitations: "Invitations",
};

interface RuleAuditModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export default function RuleAuditModal({
  open,
  onOpenChange,
}: RuleAuditModalProps) {
  const activeAccountId = useMail((s) => s.activeAccountId);
  const applyRuleSuggestions = useMailSmartViews((s) => s.applyRuleSuggestions);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [suggestions, setSuggestions] = useState<RuleSuggestion[]>([]);
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(new Set());

  const keyOf = (s: RuleSuggestion) => `${s.matchType}:${s.matchValue}`;

  useEffect(() => {
    if (!open || !activeAccountId) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setSuggestions([]);
    setSelectedKeys(new Set());

    void mailSuggestClassificationRules(activeAccountId)
      .then((items) => {
        if (cancelled) return;
        setSuggestions(items);
        setSelectedKeys(new Set(items.map(keyOf)));
        setLoading(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(describeIpcError(err));
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [open, activeAccountId]);

  const toggleItem = (key: string) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const selectedItems = suggestions.filter((s) => selectedKeys.has(keyOf(s)));

  const handleApply = async () => {
    if (!activeAccountId || selectedItems.length === 0) return;
    setSaving(true);
    try {
      await applyRuleSuggestions(activeAccountId, selectedItems);
      onOpenChange(false);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        data-testid="rule-audit-modal"
        className="overflow-hidden sm:max-w-lg"
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Sparkles className="size-4 text-primary" />
            Audit Inbox &amp; Suggest Rules
          </DialogTitle>
          <DialogDescription>
            Review AI-proposed local classification rules for recent uncovered
            Inbox senders. Nothing changes until you approve.
          </DialogDescription>
        </DialogHeader>

        <div className="flex max-h-80 min-w-0 flex-col gap-2 overflow-x-hidden overflow-y-auto py-1">
          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-ui-sm text-foreground-subtle">
              <Loader2 className="size-4 animate-spin" />
              <span>Analyzing recent Inbox senders…</span>
            </div>
          ) : error ? (
            <p className="rounded-xl border border-destructive/30 bg-destructive/10 px-3 py-2.5 text-ui-xs text-destructive">
              {error}
            </p>
          ) : suggestions.length === 0 ? (
            <div className="rounded-xl border border-border bg-m3-surface-low px-4 py-6 text-center">
              <p className="text-ui-sm font-medium text-foreground">
                No new rules to suggest
              </p>
              <MutedCaption as="p" className="mt-1">
                Your recent Inbox senders are already well-covered by existing
                rules and built-in heuristics.
              </MutedCaption>
            </div>
          ) : (
            suggestions.map((item) => {
              const key = keyOf(item);
              const checked = selectedKeys.has(key);
              const displayMatch =
                item.matchType === "sender_domain"
                  ? `*@${item.matchValue}`
                  : item.matchValue;
              return (
                <label
                  key={key}
                  data-testid={`rule-suggestion-${item.matchValue}`}
                  className="flex cursor-pointer items-start gap-3 rounded-xl border border-border bg-m3-surface-low px-3 py-2.5 transition-colors hover:bg-surface-hover"
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleItem(key)}
                    className="mt-0.5 size-4 shrink-0 accent-primary"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate font-mono text-ui-xs font-medium text-foreground">
                        {displayMatch}
                      </span>
                      <span className="rounded-full bg-m3-secondary-container px-2 py-0.5 text-[11px] font-medium text-m3-on-secondary-container">
                        {CATEGORY_LABELS[item.targetCategory]}
                      </span>
                      <span className="text-[11px] text-foreground-subtlest">
                        {item.messageCount}{" "}
                        {item.messageCount === 1 ? "msg" : "msgs"}
                      </span>
                    </div>
                    <p className="mt-1 text-ui-xs text-foreground-subtle">
                      {item.reason}
                    </p>
                    {item.sampleSubject ? (
                      <MutedCaption as="p" className="mt-0.5 truncate">
                        e.g. “{item.sampleSubject}”
                      </MutedCaption>
                    ) : null}
                  </div>
                </label>
              );
            })
          )}
        </div>

        <DialogFooter className="mt-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={saving}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            type="button"
            variant="default"
            size="sm"
            data-testid="rule-audit-apply-btn"
            disabled={loading || saving || selectedItems.length === 0}
            onClick={() => void handleApply()}
          >
            <Check className="size-3.5" />
            Save {selectedItems.length}{" "}
            {selectedItems.length === 1 ? "rule" : "rules"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
