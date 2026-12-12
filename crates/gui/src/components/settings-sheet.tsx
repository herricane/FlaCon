// Settings sheet. Theme, language and the general switches apply at once; the proxy port and the TUN
// bypass apply when acceleration starts, so they are locked while it runs.

import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart"
import * as React from "react"
import { useTranslation } from "react-i18next"

import { Segmented } from "@/components/segmented"
import { useTheme } from "@/components/theme-provider"
import { Field, FieldContent, FieldDescription, FieldError, FieldGroup, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet"
import { Switch } from "@/components/ui/switch"
import { setLangChoice, storedLangChoice, type LangChoice } from "@/i18n"
import { api, inAndroid, inTauri } from "@/lib/api"
import { platform } from "@/lib/platform"
import { setPref, usePrefs } from "@/lib/prefs"
import { cn } from "@/lib/utils"

export function SettingsSheet({
  open,
  onOpenChange,
  locked,
  port,
  bypassTun,
  onPortChange,
  onBypassChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** Acceleration is running (or starting): port and bypass can't change. */
  locked: boolean
  port: number
  bypassTun: boolean
  /** Saves the port; rejects with a message to show. */
  onPortChange: (port: number) => Promise<void>
  onBypassChange: (on: boolean) => Promise<void>
}) {
  const { t } = useTranslation()
  const { theme, setTheme } = useTheme()
  const [lang, setLang] = React.useState<LangChoice>(storedLangChoice)
  const [autostart, setAutostart] = React.useState(false)
  const [hideDock, setHideDock] = React.useState(false)
  const prefs = usePrefs()

  React.useEffect(() => {
    if (!open) return
    if (inTauri) void isEnabled().then(setAutostart).catch(() => {})
    if (platform === "mac") void api.hideDock().then(setHideDock).catch(() => {})
  }, [open])

  const toggleHideDock = async (on: boolean) => {
    setHideDock(on)
    try {
      await api.setHideDock(on)
    } catch {
      setHideDock(!on)
    }
  }

  const toggleAutostart = async (on: boolean) => {
    setAutostart(on)
    if (!inTauri) return
    try {
      await (on ? enable() : disable())
    } catch {
      setAutostart(!on)
    }
  }

  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side="bottom"
        className="max-h-[75svh] gap-3 rounded-t-2xl px-5 pt-2 pb-(--safe-bottom,0px) outline-none"
        // Focus the sheet itself, not the first control, so nothing looks selected on open
        onOpenAutoFocus={(e) => {
          e.preventDefault()
          ;(e.currentTarget as HTMLElement | null)?.focus()
        }}
      >
        <div className="mx-auto mb-1 h-1 w-9 rounded-full bg-border" aria-hidden />
        <SheetHeader className="p-0">
          <SheetTitle>{t("settings.title")}</SheetTitle>
          <SheetDescription className="sr-only">{t("settings.title")}</SheetDescription>
        </SheetHeader>

        {/* At most three quarters of the window: the settings scroll below the pinned title */}
        <div className="-mx-5 min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pb-6">
          <FieldGroup className="gap-4">
            <Field>
              <FieldLabel className="text-xs text-faint">{t("settings.appearance")}</FieldLabel>
              <Segmented
                id="theme"
                aria-label={t("settings.appearance")}
                value={theme}
                onChange={setTheme}
                options={[
                  { value: "system", label: t("settings.system") },
                  { value: "light", label: t("settings.light") },
                  { value: "dark", label: t("settings.dark") },
                ]}
              />
            </Field>

            <Field>
              <FieldLabel htmlFor="lang" className="text-xs text-faint">
                {t("settings.language")}
              </FieldLabel>
              <Select
                value={lang}
                onValueChange={(v) => {
                  setLang(v as LangChoice)
                  setLangChoice(v as LangChoice)
                }}
              >
                {/* Extra right padding keeps the chevron off the edge */}
                <SelectTrigger id="lang" className="h-9 w-full pr-3.5 pl-3">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectGroup>
                    <SelectItem value="auto">{t("settings.followSystem")}</SelectItem>
                    <SelectItem value="en">English</SelectItem>
                    <SelectItem value="zh-Hans">简体中文</SelectItem>
                  </SelectGroup>
                </SelectContent>
              </Select>
            </Field>

            <Section title={t("settings.network")}>
              {locked && <p className="pb-1 text-[11.5px] text-faint">{t("settings.locked")}</p>}
              {/* Re-keyed on open so the field starts from the saved port */}
              <PortField key={`${port}-${open}`} port={port} locked={locked} onCommit={onPortChange} />
              <Field orientation="horizontal" data-disabled={locked} className="border-t py-2.5 has-[>[data-slot=field-content]]:items-center">
                <FieldContent className={locked ? "opacity-50" : undefined}>
                  <FieldLabel htmlFor="bypass">{t("settings.bypass")}</FieldLabel>
                  <FieldDescription className="text-[11.5px]">{t("settings.bypassHint")}</FieldDescription>
                </FieldContent>
                <Switch
                  id="bypass"
                  checked={bypassTun}
                  disabled={locked}
                  onCheckedChange={(on) => void onBypassChange(on)}
                />
              </Field>
            </Section>

            <Section title={t("settings.general")}>
              {/* Android: no launch at login, and closing the app never stops acceleration */}
              {!inAndroid && (
                <SwitchRow
                  id="autostart"
                  label={t("settings.launch")}
                  hint={t(platform === "mac" ? "settings.launchHintMac" : "settings.launchHint")}
                  checked={autostart}
                  onChange={(on) => void toggleAutostart(on)}
                  first
                />
              )}
              <SwitchRow
                id="auto-accelerate"
                label={t("settings.autoStart")}
                hint={t("settings.autoStartHint")}
                checked={prefs.autoStart}
                onChange={(on) => setPref("autoStart", on)}
                first={inAndroid}
              />
              {!inAndroid && (
                <SwitchRow
                  id="keep-running"
                  label={t("settings.keepRunning")}
                  hint={t(platform === "mac" ? "settings.keepRunningHintMac" : "settings.keepRunningHint")}
                  checked={!prefs.closeQuits}
                  onChange={(on) => setPref("closeQuits", !on)}
                />
              )}
              {platform === "mac" && (
                <SwitchRow
                  id="hide-dock"
                  label={t("settings.hideDock")}
                  hint={t("settings.hideDockHint")}
                  checked={hideDock}
                  onChange={(on) => void toggleHideDock(on)}
                />
              )}
            </Section>
          </FieldGroup>
        </div>
      </SheetContent>
    </Sheet>
  )
}

function PortField({
  port,
  locked,
  onCommit,
}: {
  port: number
  locked: boolean
  onCommit: (port: number) => Promise<void>
}) {
  const { t } = useTranslation()
  const [text, setText] = React.useState(String(port))
  const [error, setError] = React.useState<string | null>(null)

  const commit = async () => {
    const n = Number(text)
    if (!Number.isInteger(n) || n < 1 || n > 65535) {
      setError(t("errors.invalid_port"))
      return
    }
    setError(null)
    if (n === port) return
    try {
      await onCommit(n)
    } catch (e) {
      setError(String(e))
      setText(String(port))
    }
  }

  return (
    <Field orientation="horizontal" data-disabled={locked} className="py-2.5 has-[>[data-slot=field-content]]:items-center">
      <FieldContent className={locked ? "opacity-50" : undefined}>
        <FieldLabel htmlFor="port">{t("settings.port")}</FieldLabel>
        <FieldDescription className="text-[11.5px]">{t("settings.portHint")}</FieldDescription>
        {error && <FieldError>{error}</FieldError>}
      </FieldContent>
      <Input
        id="port"
        inputMode="numeric"
        className="h-8 w-20 text-right font-mono"
        value={text}
        disabled={locked}
        aria-invalid={error ? true : undefined}
        onChange={(e) => setText(e.target.value.replace(/\D/g, "").slice(0, 5))}
        onBlur={commit}
        onKeyDown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
      />
    </Field>
  )
}

/** A titled group of settings, its rows divided by rules. */
function Section({ title, children }: { title: string; children: React.ReactNode }) {
  const id = React.useId()
  return (
    <div role="group" aria-labelledby={id} className="grid">
      <p id={id} className="pb-1 text-xs font-medium text-faint">
        {title}
      </p>
      {children}
    </div>
  )
}

function SwitchRow({
  id,
  label,
  hint,
  checked,
  onChange,
  first = false,
}: {
  id: string
  label: string
  hint: string
  checked: boolean
  onChange: (on: boolean) => void
  first?: boolean
}) {
  return (
    <Field
      orientation="horizontal"
      // Centre the switch on the label and its hint (Field aligns rows with a hint to the top)
      className={cn("py-2.5 has-[>[data-slot=field-content]]:items-center", !first && "border-t")}
    >
      <FieldContent>
        <FieldLabel htmlFor={id}>{label}</FieldLabel>
        <FieldDescription className="text-[11.5px]">{hint}</FieldDescription>
      </FieldContent>
      <Switch id={id} checked={checked} onCheckedChange={onChange} />
    </Field>
  )
}
