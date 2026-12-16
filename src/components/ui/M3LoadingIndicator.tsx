import { cn } from "@/components/lib/utils";

export interface M3LoadingIndicatorProps {
  /** Optional circular container (`primary container` or `tertiary container`) for
   *  overlaying on top of other content per M3 Loading Indicator guidelines. */
  contained?: boolean;
  tone?: "primary" | "tertiary";
  size?: "sm" | "md" | "lg";
  label?: string;
  className?: string;
}

const SIZE_MAP = {
  sm: { outer: "size-5", shape: "size-3" },
  md: { outer: "size-8", shape: "size-4.5" },
  lg: { outer: "size-12", shape: "size-7" },
} as const;

/**
 * M3 Expressive Loading Indicator — hero moment for indeterminate waits
 * (200ms–5s) such as Mail Assistant thinking or quick AI actions.
 * Cycles smoothly through organic Material silhouettes using `.m3-loading-shape`
 * and stops automatically under `prefers-reduced-motion`.
 */
export function M3LoadingIndicator({
  contained = false,
  tone = "tertiary",
  size = "sm",
  label = "Loading",
  className,
}: M3LoadingIndicatorProps) {
  const dims = SIZE_MAP[size];
  const containerTone =
    tone === "tertiary"
      ? "bg-m3-tertiary-container text-m3-on-tertiary-container"
      : "bg-m3-primary-container text-m3-on-primary-container";
  const shapeTone =
    contained
      ? "bg-current"
      : tone === "tertiary"
        ? "bg-m3-tertiary"
        : "bg-primary";

  return (
    <span
      role="progressbar"
      aria-label={label}
      data-slot="m3-loading-indicator"
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-full",
        contained ? [dims.outer, containerTone] : dims.shape,
        className,
      )}
    >
      <span
        aria-hidden="true"
        className={cn("m3-loading-shape block", dims.shape, shapeTone)}
      />
    </span>
  );
}
