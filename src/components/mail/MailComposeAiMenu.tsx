import { useEffect, useMemo, useState } from "react";
import { ArrowLeft, ChevronRight, Sparkles } from "lucide-react";
import type { ComposeAssistAction, ComposeTone } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

const TONE_OPTIONS: readonly { tone: ComposeTone; label: string }[] = [
  { tone: "friendlier", label: "Friendlier" },
  { tone: "moreFormal", label: "More formal" },
  { tone: "moreDirect", label: "More direct" },
  { tone: "moreConfident", label: "More confident" },
];

const TRANSLATE_LANGUAGES: readonly string[] = [
  "English",
  "Spanish",
  "French",
  "German",
  "Italian",
  "Portuguese",
  "Dutch",
  "Polish",
  "Russian",
  "Ukrainian",
  "Turkish",
  "Arabic",
  "Hebrew",
  "Hindi",
  "Japanese",
  "Korean",
  "Chinese (Simplified)",
  "Chinese (Traditional)",
  "Vietnamese",
  "Thai",
  "Indonesian",
  "Swedish",
  "Norwegian",
  "Danish",
  "Greek",
];

type MenuPage = "main" | "tone" | "translate";

export interface MailComposeAiMenuProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  isReplying: boolean;
  disabled?: boolean;
  onOpenWords: (mode: "reply" | "write" | "ask") => void;
  onRunAction: (action: ComposeAssistAction) => void;
}

const ITEM_BUTTON_CLASS =
  "flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 text-left text-ui-sm text-foreground transition-colors hover:bg-hover focus-visible:bg-hover focus-visible:outline-none";

export function MailComposeAiMenu({
  open,
  onOpenChange,
  isReplying,
  disabled = false,
  onOpenWords,
  onRunAction,
}: MailComposeAiMenuProps) {
  const [page, setPage] = useState<MenuPage>("main");
  const [languageQuery, setLanguageQuery] = useState("");
  const lastTranslateLanguage = useMail(
    (s) => s.settings?.lastTranslateLanguage ?? null,
  );

  useEffect(() => {
    if (!open) {
      setPage("main");
      setLanguageQuery("");
    }
  }, [open]);

  const orderedLanguages = useMemo(() => {
    if (!lastTranslateLanguage) return TRANSLATE_LANGUAGES;
    const pinnedLower = lastTranslateLanguage.toLowerCase();
    return [
      lastTranslateLanguage,
      ...TRANSLATE_LANGUAGES.filter((l) => l.toLowerCase() !== pinnedLower),
    ];
  }, [lastTranslateLanguage]);

  const trimmedQuery = languageQuery.trim();
  const filteredLanguages = useMemo(() => {
    if (!trimmedQuery) return orderedLanguages;
    const q = trimmedQuery.toLowerCase();
    return orderedLanguages.filter((l) => l.toLowerCase().includes(q));
  }, [orderedLanguages, trimmedQuery]);

  const hasExactLanguageMatch = useMemo(() => {
    if (!trimmedQuery) return true;
    const q = trimmedQuery.toLowerCase();
    return filteredLanguages.some((l) => l.toLowerCase() === q);
  }, [filteredLanguages, trimmedQuery]);

  const customLanguage = trimmedQuery.slice(0, 60);

  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          disabled={disabled}
          aria-label="AI writing help"
          title="AI writing help (⌘J)"
          data-testid="mail-composer-ai-trigger"
        >
          <Sparkles className="size-3.5" />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        side="top"
        sideOffset={8}
        data-testid="mail-composer-ai-menu"
        className="w-56 p-1.5"
      >
        {page === "main" ? (
          <div className="flex flex-col gap-0.5" role="menu" aria-label="AI writing actions">
            {isReplying ? (
              <button
                type="button"
                role="menuitem"
                className={ITEM_BUTTON_CLASS}
                onClick={() => onOpenWords("reply")}
              >
                <span>Reply…</span>
              </button>
            ) : null}
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onOpenWords("write")}
            >
              <span>Write…</span>
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onRunAction({ kind: "improve" })}
            >
              <span>Improve</span>
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onRunAction({ kind: "fixGrammar" })}
            >
              <span>Fix grammar</span>
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onRunAction({ kind: "shorten" })}
            >
              <span>Shorten</span>
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onRunAction({ kind: "expand" })}
            >
              <span>Expand</span>
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => setPage("tone")}
            >
              <span>Change tone…</span>
              <ChevronRight className="size-3.5 text-foreground-subtle" />
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => setPage("translate")}
            >
              <span>Translate to…</span>
              <ChevronRight className="size-3.5 text-foreground-subtle" />
            </button>
            <button
              type="button"
              role="menuitem"
              className={ITEM_BUTTON_CLASS}
              onClick={() => onOpenWords("ask")}
            >
              <span>Ask…</span>
            </button>
          </div>
        ) : page === "tone" ? (
          <div className="flex flex-col gap-0.5" role="menu" aria-label="Change tone">
            <button
              type="button"
              className="mb-0.5 flex w-full items-center gap-1.5 rounded-xl px-2 py-1 text-left text-ui-xs font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
              onClick={() => setPage("main")}
            >
              <ArrowLeft className="size-3" />
              <span>Change tone</span>
            </button>
            {TONE_OPTIONS.map(({ tone, label }) => (
              <button
                key={tone}
                type="button"
                role="menuitem"
                className={ITEM_BUTTON_CLASS}
                onClick={() => onRunAction({ kind: "changeTone", tone })}
              >
                <span>{label}</span>
              </button>
            ))}
          </div>
        ) : (
          <div className="flex flex-col gap-1" role="menu" aria-label="Translate to">
            <button
              type="button"
              className="flex w-full items-center gap-1.5 rounded-xl px-2 py-1 text-left text-ui-xs font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
              onClick={() => {
                setPage("main");
                setLanguageQuery("");
              }}
            >
              <ArrowLeft className="size-3" />
              <span>Translate to</span>
            </button>
            <Input
              autoFocus
              aria-label="Language"
              placeholder="Search or type a language…"
              value={languageQuery}
              onChange={(e) => setLanguageQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  const chosen =
                    filteredLanguages[0] ?? (customLanguage || null);
                  if (chosen) {
                    onRunAction({ kind: "translate", language: chosen });
                  }
                }
              }}
              className="h-8 text-ui-sm"
            />
            <div className="max-h-48 overflow-y-auto">
              {filteredLanguages.map((lang) => (
                <button
                  key={lang}
                  type="button"
                  role="menuitem"
                  className={ITEM_BUTTON_CLASS}
                  onClick={() => onRunAction({ kind: "translate", language: lang })}
                >
                  <span className="truncate">{lang}</span>
                </button>
              ))}
              {!hasExactLanguageMatch && customLanguage ? (
                <button
                  type="button"
                  role="menuitem"
                  className={ITEM_BUTTON_CLASS}
                  onClick={() =>
                    onRunAction({ kind: "translate", language: customLanguage })
                  }
                >
                  <span className="truncate">
                    Translate to “{customLanguage}”
                  </span>
                </button>
              ) : null}
            </div>
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}
