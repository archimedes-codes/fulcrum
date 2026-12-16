import * as React from "react";
import { Check } from "lucide-react";
import { Switch as SwitchPrimitive } from "radix-ui";

import { cn } from "@/components/lib/utils";

/**
 * M3 Expressive Switch (desktop-adapted proportions):
 * - Pill track (`CornerFull`) with 2px outline when off and `primary` fill when on
 * - Handle grows smoothly from unselected → selected (with check icon) and
 *   expands slightly on press using M3 fast spatial spring timing.
 */
function Switch({
  className,
  size = "default",
  ...props
}: React.ComponentProps<typeof SwitchPrimitive.Root> & {
  size?: "sm" | "default";
}) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        "peer group/switch relative inline-flex shrink-0 cursor-pointer items-center rounded-full border-2 outline-none transition-[background-color,border-color] duration-150 after:absolute after:-inset-x-2 after:-inset-y-2 focus-visible:ring-2 focus-visible:ring-input-border-focused/40 aria-invalid:ring-2 aria-invalid:ring-destructive/20 data-[size=default]:h-[26px] data-[size=default]:w-[44px] data-[size=sm]:h-[22px] data-[size=sm]:w-[36px] data-checked:border-primary data-checked:bg-primary data-unchecked:border-border-hover data-unchecked:bg-m3-surface-highest data-disabled:cursor-not-allowed data-disabled:opacity-45",
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        style={{
          transition:
            "transform var(--m3-dur-fast-spatial) var(--m3-ease-fast-spatial), width var(--m3-dur-fast-spatial) var(--m3-ease-fast-spatial), height var(--m3-dur-fast-spatial) var(--m3-ease-fast-spatial), background-color var(--m3-dur-fast-effects) var(--m3-ease-fast-effects)",
        }}
        className={cn(
          "pointer-events-none flex items-center justify-center rounded-full ring-0",
          "group-data-[size=default]/switch:data-unchecked:ml-[3px] group-data-[size=default]/switch:data-unchecked:size-[14px] group-data-[size=default]/switch:data-checked:size-[20px] group-data-[size=default]/switch:data-checked:translate-x-[19px] group-active/switch:scale-110",
          "group-data-[size=sm]/switch:data-unchecked:ml-[2px] group-data-[size=sm]/switch:data-unchecked:size-[12px] group-data-[size=sm]/switch:data-checked:size-[16px] group-data-[size=sm]/switch:data-checked:translate-x-[15px]",
          "data-checked:bg-primary-foreground data-checked:text-primary data-unchecked:bg-foreground-subtle data-unchecked:text-transparent",
        )}
      >
        <Check
          aria-hidden="true"
          strokeWidth={3}
          className="size-3 opacity-0 transition-opacity duration-150 group-data-[state=checked]/switch:opacity-100"
        />
      </SwitchPrimitive.Thumb>
    </SwitchPrimitive.Root>
  );
}

export { Switch };
