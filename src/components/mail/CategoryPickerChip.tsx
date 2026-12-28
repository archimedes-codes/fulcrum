import { useEffect, useRef, useState } from "react";
import {
  Bell,
  Calendar,
  Check,
  ChevronDown,
  Newspaper,
  Sparkles,
  User,
} from "lucide-react";
import type { SmartCategory } from "../../lib/tauri";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";
import { Chip } from "../ui/chip";

const CATEGORY_OPTIONS: readonly {
  id: SmartCategory;
  label: string;
  icon: typeof User;
}[] = [
  { id: "people", label: "Direct", icon: User },
  { id: "notifications", label: "Notifications", icon: Bell },
  { id: "newsletters", label: "Newsletters", icon: Newspaper },
  { id: "invitations", label: "Invitations", icon: Calendar },
];

interface CategoryPickerChipProps {
  accountId: string;
  threadId: string;
  category: SmartCategory;
  senderEmail?: string | null;
}

export default function CategoryPickerChip({
  accountId,
  threadId,
  category,
  senderEmail,
}: CategoryPickerChipProps) {
  const reclassifyThread = useMailSmartViews((s) => s.reclassifyThread);
  const saveClassificationRule = useMailSmartViews(
    (s) => s.saveClassificationRule,
  );
  const [open, setOpen] = useState(false);
  const [learnPrompt, setLearnPrompt] = useState<{
    category: SmartCategory;
    sender: string;
    domain: string | null;
  } | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setOpen(false);
    setLearnPrompt(null);
  }, [threadId]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => window.removeEventListener("mousedown", onPointerDown);
  }, [open]);

  const current =
    CATEGORY_OPTIONS.find((opt) => opt.id === category) ?? CATEGORY_OPTIONS[0]!;
  const CurrentIcon = current.icon;

  const handleSelect = async (nextCategory: SmartCategory) => {
    setOpen(false);
    if (nextCategory === category) return;
    const updated = await reclassifyThread(accountId, threadId, nextCategory);
    if (updated && senderEmail && senderEmail.includes("@")) {
      const normalized = senderEmail.trim().toLowerCase();
      const domain = normalized.split("@")[1] ?? null;
      setLearnPrompt({ category: nextCategory, sender: normalized, domain });
    }
  };

  const handleSaveRule = async (
    matchType: "sender_email" | "sender_domain",
    matchValue: string,
  ) => {
    if (!learnPrompt) return;
    await saveClassificationRule({
      accountId,
      matchType,
      matchValue,
      targetCategory: learnPrompt.category,
      source: "user",
    });
    setLearnPrompt(null);
  };

  const promptLabel = learnPrompt
    ? CATEGORY_OPTIONS.find((o) => o.id === learnPrompt.category)?.label ??
      learnPrompt.category
    : "";

  return (
    <div ref={containerRef} className="relative inline-flex flex-wrap items-center gap-1.5">
      <Chip
        variant="assist"
        data-testid="mail-category-chip"
        aria-expanded={open}
        aria-haspopup="menu"
        onClick={() => setOpen((prev) => !prev)}
        icon={<CurrentIcon className="size-3.5 text-foreground-subtle" />}
      >
        <span>{current.label}</span>
        <ChevronDown className="size-3 text-foreground-subtlest" />
      </Chip>

      {open ? (
        <div
          role="menu"
          data-testid="mail-category-menu"
          className="absolute left-0 top-full z-30 mt-1 flex min-w-[172px] flex-col gap-0.5 rounded-2xl border border-popover-border bg-popover p-1.5 shadow-md"
        >
          {CATEGORY_OPTIONS.map((opt) => {
            const Icon = opt.icon;
            const selected = opt.id === category;
            return (
              <button
                key={opt.id}
                type="button"
                role="menuitem"
                data-testid={`mail-category-option-${opt.id}`}
                onClick={() => void handleSelect(opt.id)}
                className={cn(
                  "flex w-full cursor-pointer items-center gap-2 rounded-xl px-2.5 py-1.5 text-left text-ui-sm transition-colors",
                  selected
                    ? "bg-m3-secondary-container font-medium text-m3-on-secondary-container"
                    : "text-foreground hover:bg-surface-hover",
                )}
              >
                <Icon className="size-3.5 shrink-0" />
                <span className="flex-1">{opt.label}</span>
                {selected ? <Check className="size-3.5 shrink-0" /> : null}
              </button>
            );
          })}
        </div>
      ) : null}

      {learnPrompt ? (
        <div
          data-testid="mail-learn-rule-prompt"
          className="inline-flex flex-wrap items-center gap-1.5 rounded-full border border-m3-outline-variant bg-m3-surface-low px-2.5 py-0.5 text-ui-xs text-foreground-subtle"
        >
          <Sparkles className="size-3 shrink-0 text-primary" />
          <span>Always put</span>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            data-testid="mail-learn-sender-btn"
            onClick={() =>
              void handleSaveRule("sender_email", learnPrompt.sender)
            }
            className="h-5 px-1.5 text-ui-xs font-semibold text-primary hover:bg-primary/10"
          >
            {learnPrompt.sender}
          </Button>
          {learnPrompt.domain ? (
            <>
              <span>or</span>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                data-testid="mail-learn-domain-btn"
                onClick={() =>
                  void handleSaveRule("sender_domain", learnPrompt.domain!)
                }
                className="h-5 px-1.5 text-ui-xs font-semibold text-primary hover:bg-primary/10"
              >
                *@{learnPrompt.domain}
              </Button>
            </>
          ) : null}
          <span>in {promptLabel}?</span>
          <button
            type="button"
            aria-label="Dismiss rule suggestion"
            onClick={() => setLearnPrompt(null)}
            className="ml-0.5 cursor-pointer text-foreground-subtlest hover:text-foreground"
          >
            ×
          </button>
        </div>
      ) : null}
    </div>
  );
}
