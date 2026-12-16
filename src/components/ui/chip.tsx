import * as React from "react";
import { Check } from "lucide-react";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "@/components/lib/utils";

/**
 * M3 Expressive Chips (Assist & Filter variants):
 * - From M3 (`input.md` § Chips): 8dp corner radius (`CornerSmall`), inline
 *   groups with >= 8dp spacing, leading checkmark on selected filter chips,
 *   `secondary container` / `on secondary container` selected fill, and
 *   `outline variant` resting stroke.
 * - Desktop-adapted (not in M3): 28px–30px visual height for high-density
 *   desktop toolbars and settings grids, plus an optional `tertiary` assist
 *   tone for Fulcrum's agentic/AI actions.
 */
const chipVariants = cva(
  "inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[8px] border px-2.5 text-ui-sm font-medium whitespace-nowrap select-none outline-none transition-[background-color,color,border-color,border-radius,transform] duration-150 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-45 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-3.5",
  {
    variants: {
      variant: {
        assist:
          "h-7 border-m3-outline-variant bg-m3-surface-low/60 text-foreground hover:bg-m3-surface-high",
        aiAssist:
          "h-7 border-transparent bg-m3-tertiary-container/70 text-m3-on-tertiary-container hover:bg-m3-tertiary-container",
        filter:
          "h-7 border-m3-outline-variant bg-transparent text-foreground-subtle hover:bg-surface-hover hover:text-foreground data-[selected=true]:border-transparent data-[selected=true]:bg-m3-secondary-container data-[selected=true]:text-m3-on-secondary-container",
      },
    },
    defaultVariants: {
      variant: "assist",
    },
  },
);

export interface ChipProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof chipVariants> {
  selected?: boolean;
  /** Leading icon when unselected (replaced by a checkmark when `selected` on filter chips). */
  icon?: React.ReactNode;
}

export function Chip({
  className,
  variant = "assist",
  selected = false,
  icon,
  children,
  ...props
}: ChipProps) {
  return (
    <button
      type="button"
      data-slot="chip"
      data-variant={variant}
      data-selected={selected ? "true" : "false"}
      aria-pressed={variant === "filter" ? selected : undefined}
      className={cn(chipVariants({ variant }), className)}
      {...props}
    >
      {variant === "filter" && selected ? (
        <Check aria-hidden="true" className="size-3.5 shrink-0" />
      ) : (
        icon
      )}
      {children}
    </button>
  );
}
