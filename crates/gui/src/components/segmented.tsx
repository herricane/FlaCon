// Segmented control (shadcn ToggleGroup) with a thumb that slides to the selected option.

import { motion } from "motion/react"
import * as React from "react"

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { cn } from "@/lib/utils"

export interface SegmentOption<T extends string> {
  value: T
  label: React.ReactNode
  icon?: React.ReactNode
}

export function Segmented<T extends string>({
  id,
  value,
  options,
  onChange,
  disabled,
  onBlockedClick,
  className,
  "aria-label": ariaLabel,
}: {
  /** Unique per control; keeps the sliding thumbs of different controls apart. */
  id: string
  value: T
  options: SegmentOption<T>[]
  onChange: (value: T) => void
  disabled?: boolean
  /** Called when the user clicks while the control is disabled (to explain why). */
  onBlockedClick?: () => void
  className?: string
  "aria-label"?: string
}) {
  return (
    <ToggleGroup
      type="single"
      value={value}
      // Radix sends "" when the active item is clicked again; keep the selection
      onValueChange={(v) => v && v !== value && onChange(v as T)}
      spacing={0}
      aria-label={ariaLabel}
      onClickCapture={disabled ? onBlockedClick : undefined}
      className={cn(
        // Inner radius = outer radius − (1px border + 3px padding), so the corners stay concentric
        "grid w-full gap-[3px] rounded-xl border bg-muted p-[3px]",
        className,
      )}
      style={{ gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))` }}
    >
      {options.map((o) => {
        const active = o.value === value
        return (
          <ToggleGroupItem
            key={o.value}
            value={o.value}
            disabled={disabled}
            className={cn(
              // The thumb shows the selection, so the item itself stays transparent
              "relative h-8 w-full rounded-[calc(var(--radius-xl)-4px)]! border-0 bg-transparent! px-1 text-[13px] font-medium text-muted-foreground hover:bg-transparent hover:text-foreground disabled:opacity-100 data-[state=on]:text-foreground",
              disabled && !active && "opacity-45!",
            )}
          >
            {active && (
              <motion.span
                layoutId={`${id}-thumb`}
                className="absolute inset-0 rounded-[calc(var(--radius-xl)-4px)] bg-card shadow-[0_1px_2px_rgb(0_0_0/0.08),0_0_0_1px_var(--border)]"
                transition={{ type: "spring", stiffness: 520, damping: 40, mass: 0.9 }}
              />
            )}
            <span className="relative z-10 flex items-center justify-center gap-1.5 [&_svg]:size-4 [&_svg]:opacity-85">
              {o.icon}
              {o.label}
            </span>
          </ToggleGroupItem>
        )
      })}
    </ToggleGroup>
  )
}
