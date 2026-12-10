import type { OcrDiagnostics } from "../api";
import { useI18n } from "../i18n";
import { Select } from "./Select";

/** Default OCR language for an installed set: Arabic+English when
 * both exist (the common case for this app's users), else English,
 * else the first real language. */
export function defaultOcrLanguage(diag: OcrDiagnostics | null): string {
  const langs = diag?.languages ?? [];
  const valid = (spec: string) => spec.split("+").every((part) => langs.includes(part));
  if (valid("ara+eng")) return "ara+eng";
  if (valid("eng")) return "eng";
  return langs.find((l) => l !== "osd") ?? "eng";
}

/** Language picker fed by the detected Tesseract tessdata — the
 * same options on the OCR, Extract and Reader surfaces. */
export function OcrLanguageSelect({
  diag,
  value,
  onChange,
  disabled,
}: {
  diag: OcrDiagnostics | null;
  value: string;
  onChange: (language: string) => void;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  const installed = diag?.languages ?? [];
  const options: { value: string; label: string }[] = [];
  if (installed.includes("ara") && installed.includes("eng")) {
    options.push({ value: "ara+eng", label: t("ocrLangArabicEnglish") });
    options.push({ value: "eng+ara", label: t("ocrLangEnglishArabic") });
  }
  for (const code of installed) {
    if (code === "osd") continue; // orientation/script detection, not a language
    const label =
      code === "ara" ? t("ocrLangArabic") : code === "eng" ? t("ocrLangEnglish") : code;
    options.push({ value: code, label });
  }
  return (
    <Select
      label={t("ocrLanguage")}
      hint={t("ocrLanguageHint")}
      value={value}
      options={options}
      onChange={(e) => onChange(e.currentTarget.value)}
      disabled={disabled || !diag?.available || options.length === 0}
    />
  );
}
