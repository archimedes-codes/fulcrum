import type { ReactNode } from "react";
import {
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  Link2,
  ShieldCheck,
} from "lucide-react";
import type { InspectedEmailLink } from "../../lib/mailLinkSafety";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";

function HighlightedUrl({ link }: { link: InspectedEmailLink }) {
  const { prefix, host, rest } = link.display;
  if (!host) {
    return <span className="break-all font-mono text-[11px]">{link.href}</span>;
  }
  return (
    <span className="break-all font-mono text-[11px]">
      <span className="text-foreground-subtle">{prefix}</span>
      <span className="font-semibold text-foreground">{host}</span>
      <span className="text-foreground-subtle">{rest}</span>
    </span>
  );
}

function SafetyBadges({ link }: { link: InspectedEmailLink }) {
  const hasDanger = link.warnings.some((w) => w.severity === "danger");
  return (
    <span className="inline-flex shrink-0 flex-wrap items-center gap-1">
      {link.warnings.map((w) => (
        <span
          key={w.kind}
          className={cn(
            "inline-flex items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-medium",
            w.severity === "danger"
              ? "bg-destructive/15 text-destructive"
              : "bg-warning/15 text-warning",
          )}
        >
          <AlertTriangle className="size-2.5 shrink-0" />
          {w.label}
        </span>
      ))}
      {!hasDanger && link.matchesSender === true ? (
        <span className="inline-flex items-center gap-0.5 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-600 dark:text-emerald-400">
          <ShieldCheck className="size-2.5 shrink-0" />
          Matches sender
        </span>
      ) : !hasDanger && link.matchesSender === false ? (
        <span className="inline-flex items-center rounded bg-surface-subtle px-1.5 py-0.5 text-[10px] font-medium text-foreground-subtle">
          External
        </span>
      ) : null}
    </span>
  );
}

export function EmailLinkHoverPreview({
  link,
}: {
  link: InspectedEmailLink | null;
}) {
  if (!link) return null;
  const hasDanger = link.warnings.some((w) => w.severity === "danger");
  const hasCaution = link.warnings.length > 0;

  return (
    <div
      data-testid="email-link-hover-preview"
      role="status"
      aria-live="polite"
      className={cn(
        "flex items-center justify-between gap-2 rounded-md border bg-popover px-2.5 py-1.5 text-ui-xs text-foreground shadow-lg",
        hasDanger
          ? "border-destructive/70"
          : hasCaution
            ? "border-warning/70"
            : "border-border",
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        {hasCaution ? (
          <AlertTriangle
            className={cn(
              "size-3.5 shrink-0",
              hasDanger ? "text-destructive" : "text-warning",
            )}
          />
        ) : link.matchesSender === true ? (
          <ShieldCheck className="size-3.5 shrink-0 text-emerald-600 dark:text-emerald-400" />
        ) : (
          <ExternalLink className="size-3.5 shrink-0 text-foreground-subtle" />
        )}
        <div className="min-w-0 truncate">
          <HighlightedUrl link={link} />
        </div>
      </div>
      <SafetyBadges link={link} />
    </div>
  );
}

export function EmailLinksInspector({
  links,
  open,
  onToggleOpen,
  onOpenLink,
  onHighlightHref,
  trailingActions,
}: {
  links: InspectedEmailLink[];
  open: boolean;
  onToggleOpen: () => void;
  onOpenLink: (href: string) => void;
  onHighlightHref?: (href: string | null) => void;
  trailingActions?: ReactNode;
}) {
  if (links.length === 0 && !trailingActions) return null;

  const dangerCount = links.filter((l) =>
    l.warnings.some((w) => w.severity === "danger"),
  ).length;
  const warningCount = links.filter((l) => l.warnings.length > 0).length;

  return (
    <div
      data-testid="email-links-inspector"
      className={cn(
        "flex flex-col gap-1.5 text-ui-xs",
        open && links.length > 0 && "rounded-md border border-border bg-card p-2",
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        {links.length > 0 ? (
          <Button
            type="button"
            variant="ghost"
            size="xs"
            aria-expanded={open}
            data-testid="email-links-inspector-toggle"
            onClick={onToggleOpen}
            className="w-fit gap-1.5 px-1.5 text-ui-xs text-foreground-subtle hover:text-foreground"
          >
            {open ? (
              <ChevronDown className="size-3 shrink-0" />
            ) : (
              <ChevronRight className="size-3 shrink-0" />
            )}
            <Link2 className="size-3.5 shrink-0" />
            <span>
              {links.length} link{links.length === 1 ? "" : "s"} in email
            </span>
            {warningCount > 0 ? (
              <span
                data-testid="email-links-warning-count"
                className={cn(
                  "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium",
                  dangerCount > 0
                    ? "bg-destructive/15 text-destructive"
                    : "bg-warning/15 text-warning",
                )}
              >
                <AlertTriangle className="size-2.5 shrink-0" />
                {warningCount} {warningCount === 1 ? "warning" : "warnings"}
              </span>
            ) : null}
          </Button>
        ) : (
          <div />
        )}
        {trailingActions ? (
          <div className="ml-auto flex shrink-0 items-center">
            {trailingActions}
          </div>
        ) : null}
      </div>

      {open && links.length > 0 ? (
        <ul
          data-testid="email-links-inspector-list"
          className="flex max-h-52 flex-col divide-y divide-border overflow-y-auto rounded border border-border bg-background"
        >
          {links.map((link) => (
            <li key={link.href}>
              <button
                type="button"
                onClick={() => onOpenLink(link.href)}
                onMouseEnter={() => onHighlightHref?.(link.href)}
                onMouseLeave={() => onHighlightHref?.(null)}
                onFocus={() => onHighlightHref?.(link.href)}
                onBlur={() => onHighlightHref?.(null)}
                title={link.href}
                className="flex w-full items-start justify-between gap-2 px-2.5 py-1.5 text-left transition-colors hover:bg-surface-hover focus-visible:bg-surface-hover focus-visible:outline-none"
              >
                <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span className="truncate text-ui-xs font-medium text-foreground">
                    {link.label}
                  </span>
                  <HighlightedUrl link={link} />
                </div>
                <div className="flex shrink-0 items-center gap-1.5 pt-0.5">
                  <SafetyBadges link={link} />
                  <ExternalLink className="size-3 text-foreground-subtlest" />
                </div>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
