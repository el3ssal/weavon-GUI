import type { MetadataEntry } from "../api";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "./Button";
import { Disclosure } from "./Disclosure";
import { IconClose, IconFolder } from "./icons";
import { Checkbox, Input } from "./Input";
import { Select } from "./Select";

export const PAGE_NUMBER_STYLES = ["plain", "page", "arabic", "padded"] as const;
export type PageNumberStyle = (typeof PAGE_NUMBER_STYLES)[number];

export const PDF_PRESETS = ["article", "report", "book", "letter", "resume", "slides"] as const;
export const PDF_STANDARDS = ["a-2b", "a-2u", "ua-1"] as const;
export const REFERENCE_DOC_FORMATS = ["docx", "pptx", "odt"] as const;

/** Reader formats where diagrams/charts render (item 14; mirrors
 * the backend's verified set — markdown_strict/markdown_phpextra
 * accept the extension but draw nothing, so they are excluded). */
export const MARKDOWN_FAMILY_FORMATS = [
  "markdown",
  "commonmark",
  "commonmark_x",
  "gfm",
  "markdown_mmd",
  "markdown_github",
] as const;

/** All convert options in one object (C). Empty string / null =
 * engine default; the request builder maps these to the API shape. */
export interface ConvertOptionsState {
  standalone: boolean;
  toc: boolean;
  tocDepth: string;
  numberSections: boolean;
  pdfEngine: string;
  pdfPreset: string;
  pdfStandard: string;
  pdfNotesEndnotes: boolean;
  pdfMaxImageMib: string;
  watermarkOn: boolean;
  watermarkText: string;
  pageNumbersOn: boolean;
  pageNumberStyle: PageNumberStyle;
  pageNumberStart: string;
  failIfWarnings: boolean;
  embedResources: boolean;
  mathSvg: boolean;
  wrap: string;
  eol: string;
  dpi: string;
  referenceDoc: string | null;
  metadata: MetadataEntry[];
  lossReport: boolean;
  diagrams: boolean;
  charts: boolean;
  chartExternalSources: boolean;
}

export const DEFAULT_CONVERT_OPTIONS: ConvertOptionsState = {
  standalone: false,
  toc: false,
  tocDepth: "",
  numberSections: false,
  pdfEngine: "",
  pdfPreset: "",
  pdfStandard: "",
  pdfNotesEndnotes: false,
  pdfMaxImageMib: "",
  watermarkOn: false,
  watermarkText: "",
  pageNumbersOn: false,
  pageNumberStyle: "plain",
  pageNumberStart: "1",
  failIfWarnings: false,
  embedResources: false,
  mathSvg: false,
  wrap: "",
  eol: "",
  dpi: "",
  referenceDoc: null,
  metadata: [],
  lossReport: true,
  diagrams: false,
  charts: false,
  chartExternalSources: false,
};

/** Preview text for a page-number style/start (mirrors the engine spec). */
export function pageNumberPreview(style: PageNumberStyle, start: number): string {
  switch (style) {
    case "page":
      return `Page ${start}`;
    case "arabic":
      return `صفحة ${start}`;
    case "padded":
      return String(start).padStart(3, "0");
    default:
      return String(start);
  }
}

/** Arabic-script ranges: watermark text in these needs the engine's
 * Arabic font, otherwise the PDF shows ? (see the warning in the UI). */
export const ARABIC_SCRIPT =
  /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/;

const METADATA_KEY = /^[A-Za-z][A-Za-z0-9_-]*$/;

/** Validation problems that must block conversion with a visible
 * reason (mirrors the backend validator; the backend re-checks). */
export function convertOptionsProblems(
  options: ConvertOptionsState,
  toFormat: string,
): {
  watermarkMissingText: boolean;
  pageNumbersInvalid: boolean;
  pdfMaxImageInvalid: boolean;
  dpiInvalid: boolean;
  metadataInvalid: boolean;
  metadataDuplicate: boolean;
  referenceMismatch: boolean;
} {
  const isPdf = toFormat === "pdf";
  const start = Number(options.pageNumberStart);
  const dpi = Number(options.dpi);
  const pdfMaxImageMib = Number(options.pdfMaxImageMib);
  const keys = options.metadata.map((m) => m.key.trim());
  return {
    watermarkMissingText:
      options.watermarkOn && isPdf && options.watermarkText.trim() === "",
    pageNumbersInvalid:
      options.pageNumbersOn &&
      isPdf &&
      !(Number.isInteger(start) && start >= 1 && start <= 999999),
    pdfMaxImageInvalid:
      options.pdfMaxImageMib.trim() !== "" &&
      isPdf &&
      !(Number.isInteger(pdfMaxImageMib) && pdfMaxImageMib >= 1 && pdfMaxImageMib <= 4096),
    dpiInvalid:
      options.dpi.trim() !== "" &&
      !(Number.isInteger(dpi) && dpi >= 1 && dpi <= 10000),
    metadataInvalid: keys.some((k) => !METADATA_KEY.test(k)),
    metadataDuplicate: new Set(keys).size !== keys.length,
    referenceMismatch:
      options.referenceDoc !== null &&
      (REFERENCE_DOC_FORMATS as readonly string[]).includes(toFormat) &&
      !options.referenceDoc.toLowerCase().endsWith(`.${toFormat}`),
  };
}

/** How many options differ from the defaults (readiness bar). */
export function nonDefaultOptionCount(options: ConvertOptionsState): number {
  const d = DEFAULT_CONVERT_OPTIONS;
  let n = 0;
  if (options.standalone !== d.standalone) n++;
  if (options.toc !== d.toc) n++;
  if (options.toc && options.tocDepth !== d.tocDepth) n++;
  if (options.numberSections !== d.numberSections) n++;
  if (options.pdfEngine !== d.pdfEngine) n++;
  if (options.pdfPreset !== d.pdfPreset) n++;
  if (options.pdfStandard !== d.pdfStandard) n++;
  if (options.pdfNotesEndnotes !== d.pdfNotesEndnotes) n++;
  if (options.pdfMaxImageMib.trim() !== d.pdfMaxImageMib) n++;
  if (options.watermarkOn !== d.watermarkOn) n++;
  if (options.pageNumbersOn !== d.pageNumbersOn) n++;
  if (options.failIfWarnings !== d.failIfWarnings) n++;
  if (options.embedResources !== d.embedResources) n++;
  if (options.mathSvg !== d.mathSvg) n++;
  if (options.wrap !== d.wrap) n++;
  if (options.eol !== d.eol) n++;
  if (options.dpi.trim() !== d.dpi) n++;
  if (options.referenceDoc !== d.referenceDoc) n++;
  if (options.metadata.length > 0) n++;
  if (options.lossReport !== d.lossReport) n++;
  if (options.diagrams !== d.diagrams) n++;
  if (options.charts !== d.charts) n++;
  if (options.charts && options.chartExternalSources !== d.chartExternalSources) n++;
  return n;
}

function advancedActiveCount(options: ConvertOptionsState): number {
  let n = 0;
  if (options.embedResources) n++;
  if (options.mathSvg) n++;
  if (options.wrap) n++;
  if (options.eol) n++;
  if (options.dpi.trim()) n++;
  if (options.referenceDoc) n++;
  if (options.metadata.length > 0) n++;
  return n;
}

export function ConvertOptionsPanel({
  options,
  onChange,
  fromFormat,
  toFormat,
  busy,
}: {
  options: ConvertOptionsState;
  onChange: (patch: Partial<ConvertOptionsState>) => void;
  fromFormat: string;
  toFormat: string;
  busy: boolean;
}) {
  const { t } = useI18n();
  const isPdf = toFormat === "pdf";
  const isMarkdownFamily = (MARKDOWN_FAMILY_FORMATS as readonly string[]).includes(
    fromFormat,
  );
  const isHtml = toFormat === "html" || toFormat === "html5";
  const isReferenceFormat = (REFERENCE_DOC_FORMATS as readonly string[]).includes(toFormat);
  const problems = convertOptionsProblems(options, toFormat);
  const pageNumberStartValue = Number(options.pageNumberStart);
  const pageNumberStartValid =
    Number.isInteger(pageNumberStartValue) &&
    pageNumberStartValue >= 1 &&
    pageNumberStartValue <= 999999;

  const pickReferenceDoc = async () => {
    const picked = await pickFile([
      { name: toFormat.toUpperCase(), extensions: [toFormat] },
    ]).catch(() => null);
    if (picked) onChange({ referenceDoc: picked });
  };

  const setMetadataRow = (index: number, patch: Partial<MetadataEntry>) => {
    onChange({
      metadata: options.metadata.map((row, i) => (i === index ? { ...row, ...patch } : row)),
    });
  };

  const enumSelect = (
    label: string,
    value: string,
    values: readonly string[],
    patch: (v: string) => Partial<ConvertOptionsState>,
    extra?: { hint?: string; disabled?: boolean },
  ) => (
    <Select
      label={label}
      hint={extra?.hint}
      value={value}
      disabled={busy || extra?.disabled}
      dir="ltr"
      onChange={(e) => onChange(patch(e.currentTarget.value))}
      options={[
        { value: "", label: t("convertDefaultOption") },
        ...values.map((v) => ({ value: v, label: v })),
      ]}
    />
  );

  return (
    <div className="stack">
      <Checkbox
        label={t("convertStandalone")}
        hint={t("convertStandaloneHint")}
        checked={options.standalone}
        onChange={(v) => onChange({ standalone: v })}
        disabled={busy}
      />
      <Checkbox
        label={t("convertToc")}
        hint={t("convertTocHint")}
        checked={options.toc}
        onChange={(v) => onChange({ toc: v })}
        disabled={busy}
      />
      {options.toc ? (
        <div style={{ maxWidth: 260 }}>
          {enumSelect(t("convertTocDepth"), options.tocDepth, ["1", "2", "3", "4", "5", "6"], (v) => ({
            tocDepth: v,
          }))}
        </div>
      ) : null}
      <Checkbox
        label={t("convertNumberSections")}
        hint={t("convertNumberSectionsHint")}
        checked={options.numberSections}
        onChange={(v) => onChange({ numberSections: v })}
        disabled={busy}
      />

      {/* Diagrams & charts (item 14): opt-in per conversion. The
          external-data consent is a separate, nested opt-in with
          its warning always visible while charts are on. */}
      <Checkbox
        label={t("convertDiagrams")}
        hint={isMarkdownFamily ? t("convertDiagramsHint") : t("convertDiagramsMarkdownOnly")}
        checked={options.diagrams && isMarkdownFamily}
        onChange={(v) => onChange({ diagrams: v })}
        disabled={busy || !isMarkdownFamily}
      />
      <Checkbox
        label={t("convertCharts")}
        hint={isMarkdownFamily ? t("convertChartsHint") : t("convertDiagramsMarkdownOnly")}
        checked={options.charts && isMarkdownFamily}
        onChange={(v) =>
          onChange(v ? { charts: true } : { charts: false, chartExternalSources: false })
        }
        disabled={busy || !isMarkdownFamily}
      />
      {options.charts && isMarkdownFamily ? (
        <div style={{ marginInlineStart: 26 }}>
          <Checkbox
            label={t("convertChartExternal")}
            hint={t("convertChartExternalHint")}
            checked={options.chartExternalSources}
            onChange={(v) => onChange({ chartExternalSources: v })}
            disabled={busy}
          />
        </div>
      ) : null}

      {/* PDF group: preset/standard beside engine-driven stamps. */}
      <div className="form-grid">
        {enumSelect(
          t("convertPdfPreset"),
          options.pdfPreset,
          PDF_PRESETS,
          (v) => ({ pdfPreset: v }),
          {
            hint: isPdf ? t("convertPdfPresetHint") : t("convertWatermarkPdfOnly"),
            disabled: !isPdf,
          },
        )}
        {enumSelect(
          t("convertPdfStandard"),
          options.pdfStandard,
          PDF_STANDARDS,
          (v) => ({ pdfStandard: v }),
          {
            hint: isPdf ? t("convertPdfStandardHint") : t("convertWatermarkPdfOnly"),
            disabled: !isPdf,
          },
        )}
      </div>
      <Checkbox
        label={t("convertWatermark")}
        hint={isPdf ? t("convertWatermarkHint") : t("convertWatermarkPdfOnly")}
        checked={options.watermarkOn}
        onChange={(v) => onChange({ watermarkOn: v })}
        disabled={busy || !isPdf}
      />
      {options.watermarkOn && isPdf ? (
        <div className="watermark-row">
          <div style={{ flex: 1, minWidth: 220 }}>
            <Input
              label={t("convertWatermarkText")}
              value={options.watermarkText}
              maxLength={60}
              disabled={busy}
              onChange={(e) => onChange({ watermarkText: e.currentTarget.value })}
              placeholder={t("convertWatermarkPlaceholder")}
            />
            {ARABIC_SCRIPT.test(options.watermarkText) ? (
              <p className="field-hint" role="note" style={{ marginTop: 6 }}>
                {t("convertWatermarkArabicWarning")}
              </p>
            ) : null}
          </div>
          <div>
            <span className="field-label">{t("convertWatermarkPreview")}</span>
            <div className="watermark-preview" aria-hidden="true">
              <span className="watermark-preview-text">
                {options.watermarkText.trim() || t("convertWatermarkPlaceholder")}
              </span>
            </div>
          </div>
        </div>
      ) : null}
      <Checkbox
        label={t("convertPageNumbers")}
        hint={isPdf ? t("convertPageNumbersHint") : t("convertPageNumbersPdfOnly")}
        checked={options.pageNumbersOn}
        onChange={(v) => onChange({ pageNumbersOn: v })}
        disabled={busy || !isPdf}
      />
      {options.pageNumbersOn && isPdf ? (
        <div className="watermark-row">
          <div style={{ flex: 1, minWidth: 220 }} className="stack">
            <Select
              label={t("convertPageNumbersStyle")}
              value={options.pageNumberStyle}
              disabled={busy}
              onChange={(e) =>
                onChange({ pageNumberStyle: e.currentTarget.value as PageNumberStyle })
              }
              options={[
                { value: "plain", label: t("convertPageNumbersStylePlain") },
                { value: "page", label: t("convertPageNumbersStylePage") },
                { value: "arabic", label: t("convertPageNumbersStyleArabic") },
                { value: "padded", label: t("convertPageNumbersStylePadded") },
              ]}
            />
            <Input
              label={t("convertPageNumbersStart")}
              type="number"
              min={1}
              max={999999}
              step={1}
              value={options.pageNumberStart}
              disabled={busy}
              onChange={(e) => onChange({ pageNumberStart: e.currentTarget.value })}
            />
            {problems.pageNumbersInvalid ? (
              <p className="error-text" role="alert">
                {t("convertPageNumbersInvalidStart")}
              </p>
            ) : null}
            {options.pageNumberStyle === "arabic" ? (
              <p className="field-hint" role="note">
                {t("convertPageNumbersArabicWarning")}
              </p>
            ) : null}
          </div>
          <div>
            <span className="field-label">{t("convertWatermarkPreview")}</span>
            <div className="page-number-preview" aria-hidden="true" dir="ltr">
              <span className="page-number-preview-text">
                {pageNumberPreview(
                  options.pageNumberStyle,
                  pageNumberStartValid ? pageNumberStartValue : 1,
                )}
              </span>
            </div>
          </div>
        </div>
      ) : null}
      <Checkbox
        label={t("convertPdfEndnotes")}
        hint={isPdf ? t("convertPdfEndnotesHint") : t("convertWatermarkPdfOnly")}
        checked={options.pdfNotesEndnotes}
        onChange={(v) => onChange({ pdfNotesEndnotes: v })}
        disabled={busy || !isPdf}
      />
      <div className="form-grid">
        <div>
          <Input
            label={t("convertPdfMaxImage")}
            hint={isPdf ? t("convertPdfMaxImageHint") : t("convertWatermarkPdfOnly")}
            type="number"
            min={1}
            max={4096}
            step={1}
            value={options.pdfMaxImageMib}
            disabled={busy || !isPdf}
            onChange={(e) => onChange({ pdfMaxImageMib: e.currentTarget.value })}
            placeholder="256"
          />
          {problems.pdfMaxImageInvalid ? (
            <p className="error-text" role="alert">
              {t("convertPdfMaxImageInvalid")}
            </p>
          ) : null}
        </div>
      </div>
      <Checkbox
        label={t("convertFailIfWarnings")}
        hint={isPdf ? t("convertFailIfWarningsHint") : t("convertFailIfWarningsPdfOnly")}
        checked={options.failIfWarnings}
        onChange={(v) => onChange({ failIfWarnings: v })}
        disabled={busy || !isPdf}
      />

      <Disclosure
        title={t("convertAdvanced")}
        activeCount={advancedActiveCount(options)}
        activeLabel={t("convertAdvancedActive")}
      >
        <Checkbox
          label={t("convertEmbedResources")}
          hint={isHtml ? t("convertEmbedResourcesHint") : t("convertHtmlOnly")}
          checked={options.embedResources}
          onChange={(v) => onChange({ embedResources: v })}
          disabled={busy || !isHtml}
        />
        <Checkbox
          label={t("convertMathSvg")}
          hint={isHtml ? t("convertMathSvgHint") : t("convertHtmlOnly")}
          checked={options.mathSvg}
          onChange={(v) => onChange({ mathSvg: v })}
          disabled={busy || !isHtml}
        />
        <div className="form-grid">
          {enumSelect(t("convertWrap"), options.wrap, ["auto", "none", "preserve"], (v) => ({
            wrap: v,
          }), { hint: t("convertWrapHint") })}
          {enumSelect(t("convertEol"), options.eol, ["lf", "crlf", "native"], (v) => ({
            eol: v,
          }))}
          <div>
            <Input
              label={t("convertDpi")}
              hint={t("convertDpiHint")}
              type="number"
              min={1}
              max={10000}
              step={1}
              dir="ltr"
              value={options.dpi}
              disabled={busy}
              onChange={(e) => onChange({ dpi: e.currentTarget.value })}
              placeholder="96"
            />
            {problems.dpiInvalid ? (
              <p className="error-text" role="alert">
                {t("convertDpiInvalid")}
              </p>
            ) : null}
          </div>
        </div>

        {isReferenceFormat ? (
          <div className="field">
            <span className="field-label">{t("convertReferenceDoc")}</span>
            <div className="row-wrap">
              <span
                className="path"
                style={{
                  flex: 1,
                  minWidth: 0,
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {options.referenceDoc ?? t("commonChooseFile")}
              </span>
              <Button size="sm" onClick={() => void pickReferenceDoc()} disabled={busy}>
                <IconFolder size={14} /> {t("commonBrowse")}
              </Button>
              {options.referenceDoc ? (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => onChange({ referenceDoc: null })}
                  disabled={busy}
                >
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
            <span className="field-hint">{t("convertReferenceDocHint")}</span>
            {problems.referenceMismatch ? (
              <p className="error-text" role="alert">
                {t("convertReferenceMismatch")}
              </p>
            ) : null}
          </div>
        ) : null}

        <div className="field">
          <span className="field-label">{t("convertMetadata")}</span>
          <span className="field-hint">{t("convertMetadataHint")}</span>
          <div className="stack" style={{ gap: 8, marginTop: 6 }}>
            {options.metadata.map((row, i) => (
              <div key={i} className="row-wrap" style={{ alignItems: "flex-end" }}>
                <div style={{ flex: "0 1 200px", minWidth: 140 }}>
                  <Input
                    label={t("convertMetadataKey")}
                    dir="ltr"
                    value={row.key}
                    disabled={busy}
                    onChange={(e) => setMetadataRow(i, { key: e.currentTarget.value })}
                    placeholder="title"
                  />
                </div>
                <div style={{ flex: "1 1 220px", minWidth: 160 }}>
                  <Input
                    label={t("convertMetadataValue")}
                    value={row.value}
                    disabled={busy}
                    onChange={(e) => setMetadataRow(i, { value: e.currentTarget.value })}
                  />
                </div>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={t("commonRemove")}
                  disabled={busy}
                  onClick={() =>
                    onChange({ metadata: options.metadata.filter((_, j) => j !== i) })
                  }
                >
                  <IconClose />
                </Button>
              </div>
            ))}
            <div>
              <Button
                size="sm"
                disabled={busy || options.metadata.length >= 32}
                onClick={() =>
                  onChange({ metadata: [...options.metadata, { key: "", value: "" }] })
                }
              >
                {t("convertMetadataAdd")}
              </Button>
            </div>
            {problems.metadataInvalid ? (
              <p className="error-text" role="alert">
                {t("convertMetadataInvalid")}
              </p>
            ) : null}
            {problems.metadataDuplicate && !problems.metadataInvalid ? (
              <p className="error-text" role="alert">
                {t("convertMetadataDuplicate")}
              </p>
            ) : null}
          </div>
        </div>

        <Checkbox
          label={t("convertLossReport")}
          hint={t("convertLossReportHint")}
          checked={options.lossReport}
          onChange={(v) => onChange({ lossReport: v })}
          disabled={busy}
        />
      </Disclosure>
    </div>
  );
}
