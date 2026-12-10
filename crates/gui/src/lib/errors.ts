// Error messages for failed commands, in the user's language.

import type { TFunction } from "i18next"

import { isCmdError } from "@/lib/api"

export function errorMessage(t: TFunction, e: unknown, port: number): string {
  if (isCmdError(e)) {
    return e.code === "port_in_use" || e.code === "listen_failed"
      ? t(`errors.${e.code}`, { port })
      : t("errors.other", { detail: e.detail })
  }
  return t("errors.other", { detail: String(e) })
}
