// "Details": selected nodes, session stats and the proxy-software note. Collapsed by default.

import { ChevronDownIcon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import type { Snapshot } from "@/lib/api"
import { formatBytes, formatRate } from "@/lib/format"

export function Details({
  snapshot,
  tunDetected,
  bypassInterface,
}: {
  snapshot: Snapshot | null
  tunDetected: boolean
  bypassInterface: string | null
}) {
  const { t } = useTranslation()
  const [open, setOpen] = React.useState(false)
  const groups = snapshot?.groups ?? []

  return (
    <Collapsible open={open} onOpenChange={setOpen} className="mt-3">
      <CollapsibleTrigger asChild>
        <button
          type="button"
          className="-mx-1.5 flex w-[calc(100%+0.75rem)] items-center justify-between rounded-md px-2 py-1.5 text-[12.5px] text-faint outline-none hover:text-muted-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
        >
          {t("details.title")}
          <ChevronDownIcon
            className={`size-3.5 transition-transform duration-200 ${open ? "rotate-180" : ""}`}
          />
        </button>
      </CollapsibleTrigger>
      {/* fill-mode-forwards: hold height 0 until unmounted, or WebKit shows one full-height frame */}
      <CollapsibleContent className="overflow-hidden data-[state=closed]:animate-collapsible-up data-[state=closed]:fill-mode-forwards data-[state=open]:animate-collapsible-down">
        <section className="rounded-[14px] border bg-card px-4 py-3.5">
          <h3 className="mb-1 text-xs font-semibold text-faint">{t("details.nodes")}</h3>
          {groups.length === 0 ? (
            <p className="py-1.5 text-[12.5px] text-faint">—</p>
          ) : (
            <ul>
              {groups.map((g) => (
                <li
                  key={g.id}
                  className="grid grid-cols-[1fr_auto_auto] items-center gap-3 border-b py-[7px] text-[12.5px] last:border-b-0"
                >
                  <span className="truncate text-muted-foreground">
                    {t(`groups.${g.id}`, { defaultValue: g.id })}
                  </span>
                  <span className="font-mono text-[11.5px] text-faint" data-selectable>
                    {g.primary ?? t("details.systemDns")}
                  </span>
                  <span className="min-w-12 text-right font-mono text-xs">
                    {g.latency_ms != null ? (
                      <>
                        <i className="mr-1.5 inline-block size-1.5 rounded-full bg-ok align-[1px]" />
                        {Math.round(g.latency_ms)} ms
                      </>
                    ) : (
                      <span className="text-faint">—</span>
                    )}
                  </span>
                </li>
              ))}
            </ul>
          )}

          {/* Style B: one shared inset strip, hairline dividers */}
          <dl className="mt-3 grid grid-cols-3 rounded-[10px] bg-muted py-2.5">
            <Stat label={t("details.downloaded")} value={formatBytes(snapshot?.bytes_down ?? 0)} />
            <Stat
              label={t("details.peak")}
              value={snapshot && snapshot.peak_rate > 0 ? formatRate(snapshot.peak_rate) : "—"}
            />
            <Stat label={t("details.connections")} value={String(snapshot?.connections_active ?? 0)} />
          </dl>

          {tunDetected && (
            <p className="mt-3 text-[11.5px] leading-relaxed text-faint">
              {bypassInterface
                ? t("details.tun", { iface: bypassInterface })
                : t("details.tunNoBypass")}
            </p>
          )}
        </section>
      </CollapsibleContent>
    </Collapsible>
  )
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="border-l px-3 first:border-l-0">
      <dt className="text-[11.5px] text-faint">{label}</dt>
      <dd className="m-0 font-mono text-[15px] font-semibold">{value}</dd>
    </div>
  )
}
