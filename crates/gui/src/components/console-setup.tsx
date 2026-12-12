// "Console setup" card: the proxy address to enter on the console, with step-by-step help.

import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { ChevronDownIcon } from "lucide-react"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { Button } from "@/components/ui/button"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { inTauri, type Platform } from "@/lib/api"

async function copy(text: string) {
  if (inTauri) return writeText(text)
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    // Older Android WebViews have no async clipboard
    const area = document.createElement("textarea")
    area.value = text
    area.style.position = "fixed"
    area.style.opacity = "0"
    document.body.append(area)
    area.select()
    const ok = document.execCommand("copy")
    area.remove()
    if (!ok) throw new Error("cannot copy")
  }
}

export function ConsoleSetup({
  host,
  port,
  platform,
}: {
  host: string | null
  port: number
  platform: Platform
}) {
  const { t } = useTranslation()
  const [copied, setCopied] = React.useState(false)
  const [open, setOpen] = React.useState(false)
  const steps =
    platform === "switch"
      ? ["switch"]
      : platform === "ps"
        ? ["ps5", "ps4"]
        : ["switch", "ps5", "ps4"]

  const onCopy = async () => {
    if (!host) return
    try {
      await copy(`${host}:${port}`)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1400)
    } catch {
      // Clipboard unavailable; the address is still on screen
    }
  }

  return (
    <section className="rounded-[14px] border bg-card px-4 py-3.5">
      <h3 className="mb-2 text-xs font-semibold text-faint">{t("setup.title")}</h3>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex gap-5">
          <div>
            <span className="block text-[11.5px] text-faint">{t("setup.server")}</span>
            <strong className="font-mono text-[17px] font-semibold" data-selectable>
              {host ?? "—"}
            </strong>
          </div>
          <div>
            <span className="block text-[11.5px] text-faint">{t("setup.port")}</span>
            <strong className="font-mono text-[17px] font-semibold" data-selectable>
              {port}
            </strong>
          </div>
        </div>
        <Button variant="outline" size="sm" onClick={onCopy} disabled={!host}>
          {copied ? t("setup.copied") : t("setup.copy")}
        </Button>
      </div>
      {!host && <p className="mt-2 text-xs text-faint">{t("setup.noHost")}</p>}

      <Collapsible open={open} onOpenChange={setOpen}>
        <CollapsibleTrigger asChild>
          <button
            type="button"
            className="mt-2 inline-flex items-center gap-1 rounded-sm text-[12.5px] text-brand outline-none hover:underline focus-visible:ring-[3px] focus-visible:ring-ring/50"
          >
            {open ? t("setup.hideHow") : t("setup.howTo")}
            <ChevronDownIcon
              className={`size-3.5 transition-transform duration-200 ${open ? "rotate-180" : ""}`}
            />
          </button>
        </CollapsibleTrigger>
        {/* fill-mode-forwards: hold height 0 until unmounted, or WebKit shows one full-height frame */}
        <CollapsibleContent className="overflow-hidden data-[state=closed]:animate-collapsible-up data-[state=closed]:fill-mode-forwards data-[state=open]:animate-collapsible-down">
          <div className="mt-2.5 grid gap-2 border-t border-dashed pt-2.5">
            {steps.map((s) => (
              <p
                key={s}
                className="text-[12.5px] leading-relaxed text-muted-foreground [&_b]:font-semibold [&_b]:text-foreground"
                // Static strings from i18n.ts (bold console names and values)
                dangerouslySetInnerHTML={{ __html: t(`setup.steps.${s}`) }}
              />
            ))}
          </div>
        </CollapsibleContent>
      </Collapsible>
    </section>
  )
}
