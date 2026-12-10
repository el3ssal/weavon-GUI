import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { en, type Dict, type TranslationKey } from "./en";
import { ar } from "./ar";
import { setErrorLanguage, type Language } from "../api";

const DICTS: Record<Language, Dict> = { en, ar };

interface I18nValue {
  language: Language;
  dict: Dict;
  t: (key: TranslationKey) => string;
  setLanguage: (lang: Language) => void;
}

const I18nContext = createContext<I18nValue | null>(null);

export function I18nProvider({
  language,
  onLanguageChange,
  children,
}: {
  language: Language;
  onLanguageChange: (lang: Language) => void;
  children: ReactNode;
}) {
  const [lang, setLang] = useState<Language>(language);

  // Keep in sync when the language is changed elsewhere (e.g. Settings).
  useEffect(() => {
    setLang(language);
  }, [language]);

  useEffect(() => {
    setErrorLanguage(lang);
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
  }, [lang]);

  const setLanguage = useCallback(
    (next: Language) => {
      setLang(next);
      onLanguageChange(next);
    },
    [onLanguageChange],
  );

  const value = useMemo<I18nValue>(
    () => ({
      language: lang,
      dict: DICTS[lang],
      t: (key: TranslationKey) => DICTS[lang][key],
      setLanguage,
    }),
    [lang, setLanguage],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const ctx = useContext(I18nContext);
  if (!ctx) throw new Error("useI18n must be used inside <I18nProvider>");
  return ctx;
}
