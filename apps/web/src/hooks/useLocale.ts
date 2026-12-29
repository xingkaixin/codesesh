import type { Accessor } from "solid-js";
import { getLocale, type Locale } from "../i18n/language";

export function useLocale(): Accessor<Locale> {
  return getLocale;
}
