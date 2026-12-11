import { useState } from "react";
import {
  api,
  errMessage,
  wordCount,
  type DocumentLinksResult,
  type ExtractAssetsResult,
  type FormatPreviewResult,
  type InspectResult,
  type InspectSectionResult,
  type LintResult,
  type RedactResult,
  type MetadataPreview,
  type MetadataStripResult,
  type RegexApplyResult,
  type RegexPreviewResult,
  type SanitizeResult,
} from "../api";
import { pickFile, pickFolder, pickSaveFile } from "../dialog";
import { samePath } from "../paths";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Checkbox, Input } from "../components/Input";
import { Select } from "../components/Select";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Spinner";
import { Tabs } from "../components/Tabs";
import { IconCopy } from "../components/icons";
import { useApp } from "../app-context";

export function Inspect() {
  const { pushToast, setStatusInfo } = useApp();
  const { t } = useI18n();
  const [path, setPath] = useState<string | null>(null);
  const [inspect, setInspect] = useState<InspectResult | null>(null);
  const [lint, setLint] = useState<LintResult | null>(null);
  const [formatted, setFormatted] = useState<FormatPreviewResult | null>(null);
  const [original, setOriginal] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<"formatted" | "original">("formatted");
  const [links, setLinks] = useState<DocumentLinksResult | null>(null);
  const [linksError, setLinksError] = useState<string | null>(null);
  const [extract, setExtract] = useState<ExtractAssetsResult | null>(null);
  const [extractBusy, setExtractBusy] = useState(false);
  const [extractError, setExtractError] = useState<string | null>(null);

  /* --- Tools: regex / metadata / sanitize (preview before apply) --- */
  const [regexPattern, setRegexPattern] = useState("");
  const [regexReplacement, setRegexReplacement] = useState("");
  const [regexResult, setRegexResult] = useState<RegexPreviewResult | null>(null);
  const [regexBusy, setRegexBusy] = useState<"preview" | "apply" | null>(null);
  const [regexError, setRegexError] = useState<string | null>(null);
  const [regexApplied, setRegexApplied] = useState<RegexApplyResult | null>(null);
  const [regexConfirmOpen, setRegexConfirmOpen] = useState(false);

  const [metaPreview, setMetaPreview] = useState<MetadataPreview | null>(null);
  const [metaBusy, setMetaBusy] = useState<"preview" | "strip" | null>(null);
  const [metaError, setMetaError] = useState<string | null>(null);
  const [metaOutput, setMetaOutput] = useState<string | null>(null);
  const [metaStripped, setMetaStripped] = useState<MetadataStripResult | null>(null);

  const [sanResult, setSanResult] = useState<SanitizeResult | null>(null);
  const [sanBusy, setSanBusy] = useState<"preview" | "apply" | null>(null);
  const [sanError, setSanError] = useState<string | null>(null);

  /* --- Phase D: inspect sections / lint options / fmt options --- */
  const [sectionTab, setSectionTab] = useState<"meta" | "ast" | "extensions">("meta");
  const [astSection, setAstSection] = useState<InspectSectionResult | null>(null);
  const [astBusy, setAstBusy] = useState(false);
  const [astError, setAstError] = useState<string | null>(null);
  const [lintDisabled, setLintDisabled] = useState<string[]>([]);
  const [lintFailOn, setLintFailOn] = useState("warning");
  const [lintBusy, setLintBusy] = useState<"rerun" | "sarif" | null>(null);
  const [lintError, setLintError] = useState<string | null>(null);
  const [sarifDone, setSarifDone] = useState<string | null>(null);
  const [fmtWrap, setFmtWrap] = useState("preserve");
  const [fmtColumns, setFmtColumns] = useState("80");
  const [fmtBusy, setFmtBusy] = useState(false);
  const [fmtError, setFmtError] = useState<string | null>(null);

  /* --- Phase D: redact (counts-only preview, verify on write) --- */
  const [redactProfile, setRedactProfile] = useState("all");
  const [redactTerms, setRedactTerms] = useState<string[]>([]);
  const [redactTermInput, setRedactTermInput] = useState("");
  const [redactPatterns, setRedactPatterns] = useState<string[]>([]);
  const [redactPatternInput, setRedactPatternInput] = useState("");
  const [redactIgnoreCase, setRedactIgnoreCase] = useState(false);
  const [redactScrub, setRedactScrub] = useState(false);
  const [redactVerify, setRedactVerify] = useState(true);
  const [redactResult, setRedactResult] = useState<RedactResult | null>(null);
  const [redactBusy, setRedactBusy] = useState<"preview" | "write" | null>(null);
  const [redactError, setRedactError] = useState<string | null>(null);
  const [redactOutput, setRedactOutput] = useState<string | null>(null);
  const [redactConfirmOpen, setRedactConfirmOpen] = useState(false);
  /* True only between a redact preview and the next input change:
   * Write requires a preview of exactly this setup (FE-5). */
  const [redactPreviewed, setRedactPreviewed] = useState(false);
  const [sanConfirmOpen, setSanConfirmOpen] = useState(false);
  const [originalTruncated, setOriginalTruncated] = useState(false);

  const run = async (filePath: string) => {
    setLoading(true);
    setError(null);
    setInspect(null);
    setLint(null);
    setFormatted(null);
    setOriginal(null);
    setLinks(null);
    setLinksError(null);
    setExtract(null);
    setExtractError(null);
    setAstSection(null);
    setAstError(null);
    setLintError(null);
    setSarifDone(null);
    setFmtError(null);
    setRedactResult(null);
    setRedactPreviewed(false);
    setRedactError(null);
    setRedactOutput(null);
    setRedactPreviewed(false);
    /* Every tool preview belongs to the previous file: reset them
     * all so Apply/Strip/Write can never act on a stale preview
     * against a different file (FE-5). */
    setRegexResult(null);
    setRegexError(null);
    setRegexApplied(null);
    setMetaPreview(null);
    setMetaError(null);
    setMetaOutput(null);
    setMetaStripped(null);
    setSanResult(null);
    setSanError(null);
    setOriginalTruncated(false);
    try {
      const columns = Number(fmtColumns);
      const [inspR, lintR, fmtR, textR] = await Promise.allSettled([
        api.inspectDocument(filePath),
        api.lintDocument(filePath, {
          disabled_rules: lintDisabled,
          fail_on: lintFailOn,
        }),
        api.formatPreview(filePath, {
          wrap: fmtWrap,
          columns:
            fmtWrap === "auto" && Number.isInteger(columns) && columns >= 20 && columns <= 500
              ? columns
              : null,
        }),
        api.readTextFile(filePath),
      ]);
      /* One failure must not hide the other results (FE-16). */
      if (inspR.status === "fulfilled") setInspect(inspR.value);
      else setError(errMessage(inspR.reason));
      if (lintR.status === "fulfilled") setLint(lintR.value);
      else setLintError(errMessage(lintR.reason));
      if (fmtR.status === "fulfilled") setFormatted(fmtR.value);
      else setFmtError(errMessage(fmtR.reason));
      if (textR.status === "fulfilled") {
        setOriginal(textR.value.content);
        setOriginalTruncated(textR.value.truncated);
      }
      setStatusInfo({
        format: inspR.status === "fulfilled" ? inspR.value.format : null,
        wordCount: textR.status === "fulfilled" ? wordCount(textR.value.content) : null,
      });
      // Link inventory is best-effort: a format the engine can inspect
      // but not turn into an AST must not fail the whole page.
      try {
        setLinks(await api.documentLinks(filePath));
      } catch (err) {
        setLinksError(errMessage(err));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setLoading(false);
    }
  };

  const pick = async () => {
    try {
      const picked = await pickFile();
      if (picked) {
        setPath(picked);
        void run(picked);
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const copyFormatted = async () => {
    if (!formatted) return;
    try {
      await navigator.clipboard.writeText(formatted.formatted);
      pushToast(t("toastCopied"), "success");
    } catch {
      pushToast(t("toastCopyFailed"), "error");
    }
  };

  const runExtract = async () => {
    if (!path) return;
    try {
      const dir = await pickFolder();
      if (!dir) return;
      setExtractBusy(true);
      setExtractError(null);
      setExtract(await api.extractAssets(path, dir));
    } catch (err) {
      setExtractError(errMessage(err));
      setExtract(null);
    } finally {
      setExtractBusy(false);
    }
  };

  const previewRegex = async () => {
    if (!path || !regexPattern) return;
    setRegexBusy("preview");
    setRegexError(null);
    setRegexApplied(null);
    try {
      setRegexResult(await api.regexPreview(path, regexPattern, regexReplacement));
    } catch (err) {
      setRegexError(errMessage(err));
      setRegexResult(null);
    } finally {
      setRegexBusy(null);
    }
  };

  const applyRegex = async () => {
    if (!path || !regexPattern) return;
    setRegexConfirmOpen(false);
    setRegexBusy("apply");
    setRegexError(null);
    try {
      const result = await api.regexApply(path, regexPattern, regexReplacement);
      pushToast(t("toolsApplied"), "success");
      await run(path);
      // run() resets tool previews for the changed file; restore
      // only the applied summary.
      setRegexApplied(result);
    } catch (err) {
      setRegexError(errMessage(err));
    } finally {
      setRegexBusy(null);
    }
  };

  const previewMetadata = async () => {
    if (!path) return;
    setMetaBusy("preview");
    setMetaError(null);
    setMetaStripped(null);
    try {
      setMetaPreview(await api.metadataPreview(path));
    } catch (err) {
      setMetaError(errMessage(err));
      setMetaPreview(null);
    } finally {
      setMetaBusy(null);
    }
  };

  const stripMetadata = async () => {
    if (!path || !metaOutput || !metaPreview) return;
    if (samePath(metaOutput, path)) {
      setMetaError(t("inspectOutputSameAsInput"));
      return;
    }
    setMetaBusy("strip");
    setMetaError(null);
    try {
      const result = await api.metadataStrip(path, metaOutput);
      setMetaStripped(result);
      pushToast(t("toolsMetadataStripped"), "success");
    } catch (err) {
      setMetaError(errMessage(err));
    } finally {
      setMetaBusy(null);
    }
  };

  const previewSanitize = async () => {
    if (!path) return;
    setSanBusy("preview");
    setSanError(null);
    try {
      setSanResult(await api.sanitizePreview(path));
    } catch (err) {
      setSanError(errMessage(err));
      setSanResult(null);
    } finally {
      setSanBusy(null);
    }
  };

  const applySanitize = async () => {
    if (!path || !sanResult) return;
    setSanConfirmOpen(false);
    setSanBusy("apply");
    setSanError(null);
    try {
      const result = await api.sanitizeApply(path);
      setSanResult(result);
      pushToast(
        result.changed ? t("toolsSanitizeApplied") : t("toolsSanitizeUnchanged"),
        "success",
      );
      void run(path);
    } catch (err) {
      setSanError(errMessage(err));
    } finally {
      setSanBusy(null);
    }
  };

  /* --- Phase D handlers: each tool re-runs independently --- */
  const lintOptions = () => ({ disabled_rules: lintDisabled, fail_on: lintFailOn });

  const rerunLint = async () => {
    if (!path) return;
    setLintBusy("rerun");
    setLintError(null);
    setSarifDone(null);
    try {
      setLint(await api.lintDocument(path, lintOptions()));
    } catch (err) {
      setLintError(errMessage(err));
    } finally {
      setLintBusy(null);
    }
  };

  const exportSarif = async () => {
    if (!path) return;
    try {
      const target = await pickSaveFile("lint.sarif", [
        { name: "SARIF", extensions: ["sarif", "json"] },
      ]);
      if (!target) return;
      setLintBusy("sarif");
      setLintError(null);
      const result = await api.lintSarifExport(path, lintOptions(), target);
      setSarifDone(result.output_path);
      pushToast(t("inspectLintSarifDone"), "success");
    } catch (err) {
      setLintError(errMessage(err));
    } finally {
      setLintBusy(null);
    }
  };

  const rerunFmt = async () => {
    if (!path) return;
    setFmtBusy(true);
    setFmtError(null);
    try {
      setFormatted(
        await api.formatPreview(path, {
          wrap: fmtWrap,
          columns:
            fmtWrap === "auto" &&
            Number.isInteger(Number(fmtColumns)) &&
            Number(fmtColumns) >= 20 &&
            Number(fmtColumns) <= 500
              ? Number(fmtColumns)
              : null,
        }),
      );
    } catch (err) {
      setFmtError(errMessage(err));
    } finally {
      setFmtBusy(false);
    }
  };

  const openSection = async (id: "meta" | "ast" | "extensions") => {
    setSectionTab(id);
    if (id !== "ast" || !path || astSection || astBusy) return;
    setAstBusy(true);
    setAstError(null);
    try {
      setAstSection(await api.inspectSection(path, "ast"));
    } catch (err) {
      setAstError(errMessage(err));
    } finally {
      setAstBusy(false);
    }
  };

  const addChip = (
    value: string,
    list: string[],
    setList: (next: string[]) => void,
    clear: () => void,
  ) => {
    const trimmed = value.trim();
    if (!trimmed || list.includes(trimmed)) return;
    setList([...list, trimmed]);
    clear();
    setRedactResult(null);
    setRedactPreviewed(false);
  };

  const redactRequest = (outputPath: string | null) => ({
    input_path: path ?? "",
    profile: redactProfile,
    terms: redactTerms,
    patterns: redactPatterns,
    ignore_case: redactIgnoreCase,
    scrub_metadata: redactScrub,
    verify: outputPath !== null && redactVerify,
    output_path: outputPath,
  });

  const previewRedact = async () => {
    if (!path) return;
    setRedactBusy("preview");
    setRedactError(null);
    try {
      setRedactResult(await api.redactDocument(redactRequest(null)));
      setRedactPreviewed(true);
    } catch (err) {
      setRedactError(errMessage(err));
      setRedactResult(null);
    setRedactPreviewed(false);
    } finally {
      setRedactBusy(null);
    }
  };

  const writeRedact = async () => {
    if (!path || !redactOutput || !redactPreviewed) return;
    if (samePath(redactOutput, path)) {
      setRedactError(t("inspectOutputSameAsInput"));
      return;
    }
    setRedactConfirmOpen(false);
    setRedactBusy("write");
    setRedactError(null);
    try {
      const result = await api.redactDocument(redactRequest(redactOutput));
      setRedactResult(result);
      if (result.output_path) {
        pushToast(t("redactWritten"), "success");
        setRedactPreviewed(false);
      }
    } catch (err) {
      setRedactError(errMessage(err));
    } finally {
      setRedactBusy(null);
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("inspectTitle")}</h1>
        <p>{t("inspectSubtitle")}</p>
      </div>

      <div className="row-wrap">
        <Button variant="primary" onClick={() => void pick()}>
          {t("commonChooseFile")}
        </Button>
        {path ? (
          <Button onClick={() => void run(path)} disabled={loading}>
            {loading ? <Spinner /> : null}
            {t("inspectRun")}
          </Button>
        ) : null}
      </div>

      {error ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{error}</p>
          </div>
        </div>
      ) : null}

      {!path ? (
        <div className="card">
          <EmptyState title={t("inspectNoFile")} hint={t("inspectNoFileHint")} />
        </div>
      ) : (
        <>
          <FileRow path={path} meta={inspect?.format ?? undefined} />
          {loading ? (
            <div className="card" style={{ display: "flex", justifyContent: "center", padding: 40 }}>
              <Spinner large />
            </div>
          ) : (
            <>
              <section className="card">
                <h2 className="card-title">{t("inspectFormat")}</h2>
                <p style={{ fontSize: 14, marginTop: 6 }}>
                  {inspect?.format ?? t("commonUnknown")}
                  {inspect?.mode ? (
                    <span className="muted">
                      {" · "}
                      {t("inspectMode")}: {inspect.mode}
                    </span>
                  ) : null}
                  {inspect?.config ? (
                    <span className="muted">
                      {" · "}
                      {t("inspectConfig")}: <span className="path">{inspect.config}</span>
                    </span>
                  ) : null}
                </p>
                {inspect?.counts ? (
                  <>
                    <h2 className="card-title" style={{ marginTop: 16 }}>
                      {t("inspectCounts")}
                    </h2>
                    <div className="row-wrap" style={{ marginTop: 8 }}>
                      {(
                        [
                          ["inspectCountBlocks", inspect.counts.blocks],
                          ["inspectCountInlines", inspect.counts.inlines],
                          ["inspectCountHeadings", inspect.counts.headings],
                          ["inspectCountTables", inspect.counts.tables],
                          ["inspectCountCode", inspect.counts.code_blocks],
                          ["inspectCountImages", inspect.counts.images],
                          ["inspectCountLinks", inspect.counts.links],
                        ] as const
                      ).map(([key, n]) => (
                        <span key={key} className="pill pill-muted">
                          {t(key)}: {n}
                        </span>
                      ))}
                    </div>
                  </>
                ) : null}
                <div style={{ marginTop: 16 }}>
                  <Tabs
                    tabs={[
                      { id: "meta", label: t("inspectSectionMeta") },
                      { id: "ast", label: t("inspectSectionAst") },
                      {
                        id: "extensions",
                        label: `${t("inspectSectionExtensions")} (${inspect?.extensions.length ?? 0})`,
                      },
                    ]}
                    active={sectionTab}
                    onChange={(id) =>
                      void openSection(id as "meta" | "ast" | "extensions")
                    }
                  />
                </div>
                <div aria-live="polite" style={{ marginTop: 10 }}>
                  {sectionTab === "meta" ? (
                    inspect && inspect.metadata_keys.length > 0 ? (
                      <div className="row-wrap">
                        {inspect.metadata_keys.map((k) => (
                          <span key={k} className="pill pill-muted mono" dir="ltr">
                            {k}
                          </span>
                        ))}
                      </div>
                    ) : (
                      <p className="muted" style={{ fontSize: 13 }}>
                        {t("inspectNoMetadata")}
                      </p>
                    )
                  ) : sectionTab === "extensions" ? (
                    inspect && inspect.extensions.length > 0 ? (
                      <p className="muted mono" dir="ltr" style={{ fontSize: 12 }}>
                        {inspect.extensions.join(" ")}
                      </p>
                    ) : (
                      <p className="muted" style={{ fontSize: 13 }}>
                        {t("inspectSectionEmpty")}
                      </p>
                    )
                  ) : astBusy ? (
                    <Spinner />
                  ) : astError ? (
                    <p className="error-text">{astError}</p>
                  ) : astSection && astSection.ast.length > 0 ? (
                    <ul className="outline-list">
                      {astSection.ast.map((line, i) => (
                        <li key={i} style={{ paddingInlineStart: line.depth * 18 }}>
                          <span className="mono" dir="ltr" style={{ fontSize: 13 }}>
                            {line.label}
                          </span>
                        </li>
                      ))}
                    </ul>
                  ) : (
                    <>
                      <p className="muted" style={{ fontSize: 13 }}>
                        {t("inspectSectionEmpty")}
                      </p>
                      {astSection?.raw ? (
                        <pre className="mono-block" style={{ marginTop: 6 }}>
                          {astSection.raw}
                        </pre>
                      ) : null}
                    </>
                  )}
                </div>
                <h2 className="card-title" style={{ marginTop: 16 }}>
                  {t("inspectHeadings")}
                </h2>
                {inspect && inspect.headings.length === 0 ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 6 }}>
                    {t("inspectNoHeadings")}
                  </p>
                ) : (
                  <ul className="outline-list" style={{ marginTop: 6 }}>
                    {(inspect?.outline.length
                      ? inspect.outline
                      : (inspect?.headings.map((title) => ({ level: 1, title })) ?? [])
                    ).map((h, i) => (
                      <li
                        key={`${i}-${h.title}`}
                        style={{ paddingInlineStart: (h.level - 1) * 16 }}
                      >
                        <span className="outline-item">
                          <span className="muted mono">H{h.level}</span> {h.title}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
                {inspect?.raw ? (
                  <details style={{ marginTop: 16 }}>
                    <summary className="card-title" style={{ cursor: "pointer" }}>
                      {t("inspectSectionRaw")}
                    </summary>
                    <pre className="mono-block" style={{ marginTop: 6 }}>
                      {inspect.raw}
                    </pre>
                  </details>
                ) : null}
              </section>

              <section className="card">
                <h2 className="card-title">{t("inspectLinks")}</h2>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("inspectLinksHint")}</p>
                {linksError ? (
                  <p className="error-text" style={{ marginTop: 8 }}>{linksError}</p>
                ) : !links || links.links.length === 0 ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                    {t("inspectLinksEmpty")}
                  </p>
                ) : (
                  <>
                    <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                      {links.links.length} · {links.broken} / {links.unchecked}{" "}
                      {t("inspectLinksSummary")}
                    </p>
                    <table className="data-table" style={{ marginTop: 6 }}>
                      <thead>
                        <tr>
                          <th>{t("inspectLinkKind")}</th>
                          <th>{t("inspectLinkText")}</th>
                          <th>{t("inspectLinkTarget")}</th>
                          <th>{t("inspectLinkStatus")}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {links.links.map((l, i) => (
                          <tr key={i}>
                            <td>{l.kind === "image" ? t("inspectKindImage") : t("inspectKindLink")}</td>
                            <td>{l.text || "—"}</td>
                            <td className="mono" dir="ltr" style={{ wordBreak: "break-all" }}>
                              {l.target}
                              {l.size_bytes !== null ? (
                                <span className="muted"> ({l.size_bytes} B)</span>
                              ) : null}
                            </td>
                            <td>
                              <span
                                className={
                                  l.status === "ok" || l.status === "anchor-ok"
                                    ? "pill pill-success"
                                    : l.status === "unchecked"
                                      ? "pill pill-muted"
                                      : "pill pill-warning"
                                }
                              >
                                {l.status === "ok"
                                  ? t("inspectStatusOk")
                                  : l.status === "missing"
                                    ? t("inspectStatusMissing")
                                    : l.status === "anchor-ok"
                                      ? t("inspectStatusAnchorOk")
                                      : l.status === "anchor-missing"
                                        ? t("inspectStatusAnchorMissing")
                                        : t("inspectStatusUnchecked")}
                              </span>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </>
                )}
                <h3 className="card-title" style={{ marginTop: 20 }}>{t("inspectExtract")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("inspectExtractHint")}</p>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button onClick={() => void runExtract()} disabled={extractBusy}>
                    {extractBusy ? <Spinner /> : null} {t("inspectExtractChoose")}
                  </Button>
                </div>
                {extractError ? (
                  <p className="error-text" style={{ marginTop: 8 }}>{extractError}</p>
                ) : null}
                {extract ? (
                  extract.assets.length === 0 ? (
                    <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                      {t("inspectExtractNone")}
                    </p>
                  ) : (
                    <>
                      <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                        {extract.assets.length} {t("inspectExtractDone")}{" "}
                        <span className="path">{extract.output_dir}</span>
                      </p>
                      <ul style={{ marginTop: 6, paddingInlineStart: 18, fontSize: 13 }}>
                        {extract.assets.map((a) => (
                          <li key={a.path}>
                            <span className="path">{a.path}</span>{" "}
                            <span className="muted">({a.size_bytes} B)</span>
                          </li>
                        ))}
                      </ul>
                    </>
                  )
                ) : null}
                {extract?.warnings ? (
                  <>
                    <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                      {t("inspectExtractWarnings")}:
                    </p>
                    <pre className="mono-block" style={{ marginTop: 6 }}>{extract.warnings}</pre>
                  </>
                ) : null}
              </section>

              <section className="card">
                <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                  <h2 className="card-title">{t("inspectLint")}</h2>
                  {lint && lint.exit_code !== null ? (
                    <span
                      className={
                        lint.exit_code === 0 ? "pill pill-success" : "pill pill-warning"
                      }
                      style={{ fontVariantNumeric: "tabular-nums" }}
                    >
                      {t("inspectLintExit")}: {lint.exit_code}
                    </span>
                  ) : null}
                </div>
                <p className="card-sub" style={{ marginTop: 8 }}>
                  {t("inspectLintDisable")}
                </p>
                <p className="field-hint">{t("inspectLintDisableHint")}</p>
                <div className="row-wrap" style={{ marginTop: 8 }} dir="ltr">
                  {Array.from({ length: 10 }, (_, i) => `W${String(i + 1).padStart(3, "0")}`).map(
                    (code) => {
                      const disabled = lintDisabled.includes(code);
                      return (
                        <button
                          key={code}
                          type="button"
                          aria-pressed={disabled}
                          className={
                            disabled ? "pill pill-warning mono" : "pill pill-muted mono"
                          }
                          style={{
                            border: "1px solid var(--border)",
                            cursor: "pointer",
                            textDecoration: disabled ? "line-through" : undefined,
                          }}
                          onClick={() =>
                            setLintDisabled(
                              disabled
                                ? lintDisabled.filter((c) => c !== code)
                                : [...lintDisabled, code].sort(),
                            )
                          }
                        >
                          {code}
                        </button>
                      );
                    },
                  )}
                </div>
                <div className="row-wrap" style={{ marginTop: 12, alignItems: "end" }}>
                  <Select
                    label={t("inspectLintFailOn")}
                    value={lintFailOn}
                    onChange={(e) => setLintFailOn(e.currentTarget.value)}
                    options={[
                      { value: "warning", label: t("inspectLintFailOnWarning") },
                      { value: "error", label: t("inspectLintFailOnError") },
                      { value: "never", label: t("inspectLintFailOnNever") },
                    ]}
                  />
                  <Button onClick={() => void rerunLint()} disabled={lintBusy !== null}>
                    {lintBusy === "rerun" ? <Spinner /> : null} {t("inspectLintRerun")}
                  </Button>
                  <Button onClick={() => void exportSarif()} disabled={lintBusy !== null}>
                    {lintBusy === "sarif" ? <Spinner /> : null} {t("inspectLintSarif")}
                  </Button>
                </div>
                {lintError ? (
                  <p className="error-text" style={{ marginTop: 8 }} role="alert">
                    {lintError}
                  </p>
                ) : null}
                {sarifDone ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 8 }} aria-live="polite">
                    {t("inspectLintSarifDone")}{" "}
                    <span className="path">{sarifDone}</span>
                  </p>
                ) : null}
                <div aria-live="polite">
                  {!lint || lint.diagnostics.length === 0 ? (
                    lint && lint.raw && lint.raw.trim() !== "[]" ? (
                      <>
                        <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                          {t("inspectLintRawFallback")}
                        </p>
                        <pre className="mono-block" style={{ marginTop: 6 }}>
                          {lint.raw}
                        </pre>
                      </>
                    ) : (
                      <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                        {t("inspectLintEmpty")}
                      </p>
                    )
                  ) : (
                    <table className="data-table" style={{ marginTop: 10 }}>
                      <thead>
                        <tr>
                          <th>{t("inspectLintSeverity")}</th>
                          <th>{t("inspectLintRule")}</th>
                          <th>{t("inspectLintSpan")}</th>
                          <th>{t("inspectLintMessage")}</th>
                          <th>{t("inspectLintHelp")}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {lint.diagnostics.map((d, i) => (
                          <tr key={i}>
                            <td>
                              <span
                                className={
                                  d.severity === "error"
                                    ? "pill pill-danger"
                                    : "pill pill-warning"
                                }
                                dir="ltr"
                              >
                                {d.severity}
                              </span>
                            </td>
                            <td className="mono" dir="ltr">
                              {d.rule}
                            </td>
                            <td
                              className="mono"
                              dir="ltr"
                              style={{ fontVariantNumeric: "tabular-nums" }}
                            >
                              {d.span?.start_line != null
                                ? `${d.span.start_line}:${d.span.start_col ?? 1}` +
                                  (d.span.end_line != null &&
                                  (d.span.end_line !== d.span.start_line ||
                                    d.span.end_col !== d.span.start_col)
                                    ? `–${d.span.end_line}:${d.span.end_col ?? ""}`
                                    : "")
                                : (d.line ?? "—")}
                            </td>
                            <td>{d.message}</td>
                            <td className="muted">{d.help ?? d.suggestion ?? "—"}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                </div>
              </section>

              <section className="card">
                <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                  <h2 className="card-title">{t("inspectFormatPreview")}</h2>
                  {formatted?.changed ? (
                    <Button size="sm" onClick={() => void copyFormatted()}>
                      <IconCopy /> {t("inspectCopyFormatted")}
                    </Button>
                  ) : null}
                </div>
                <p className="card-sub" style={{ marginTop: 4 }}>
                  {t("inspectFormatPreviewHint")}
                </p>
                <div className="row-wrap" style={{ marginTop: 12, alignItems: "end" }}>
                  <Select
                    label={t("inspectFmtWrap")}
                    value={fmtWrap}
                    onChange={(e) => setFmtWrap(e.currentTarget.value)}
                    options={[
                      { value: "preserve", label: t("inspectFmtWrapPreserve") },
                      { value: "auto", label: t("inspectFmtWrapAuto") },
                      { value: "none", label: t("inspectFmtWrapNone") },
                    ]}
                  />
                  <Input
                    label={t("inspectFmtColumns")}
                    hint={t("inspectFmtColumnsHint")}
                    type="number"
                    min={20}
                    max={500}
                    value={fmtColumns}
                    disabled={fmtWrap !== "auto"}
                    onChange={(e) => setFmtColumns(e.currentTarget.value)}
                    style={{ width: 110, fontVariantNumeric: "tabular-nums" }}
                  />
                  <Button onClick={() => void rerunFmt()} disabled={fmtBusy}>
                    {fmtBusy ? <Spinner /> : null} {t("inspectFmtRerun")}
                  </Button>
                  {formatted ? (
                    <span
                      className={
                        formatted.needs_format ? "pill pill-warning" : "pill pill-success"
                      }
                      aria-live="polite"
                    >
                      {formatted.needs_format ? t("inspectFmtNeeds") : t("inspectFmtClean")}
                    </span>
                  ) : null}
                </div>
                <p className="field-hint" style={{ marginTop: 6 }}>
                  {t("inspectFmtCheckHint")}
                </p>
                {fmtError ? (
                  <p className="error-text" style={{ marginTop: 8 }} role="alert">
                    {fmtError}
                  </p>
                ) : null}
                {formatted ? (
                  <>
                    <div style={{ marginTop: 12 }}>
                      <Tabs
                        tabs={[
                          { id: "formatted", label: t("inspectFormatted") },
                          { id: "original", label: t("inspectOriginal") },
                        ]}
                        active={tab}
                        onChange={(id) => setTab(id as "formatted" | "original")}
                      />
                    </div>
                    <pre className="mono-block" style={{ marginTop: 10 }}>
                      {tab === "formatted" ? formatted.formatted : (original ?? "")}
                    </pre>
                    {(tab === "original" && originalTruncated) ||
                    formatted.truncated_stdout ||
                    formatted.truncated_stderr ? (
                      <p className="muted" role="note" style={{ fontSize: 12, marginTop: 6 }}>
                        {t("engineOutputTruncated")}
                      </p>
                    ) : null}
                  </>
                ) : null}
              </section>

              <section className="card">
                <h2 className="card-title">{t("inspectTools")}</h2>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("inspectToolsHint")}</p>

                <h3 className="card-title" style={{ marginTop: 16 }}>{t("toolsRegex")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("toolsRegexHint")}</p>
                <div className="form-grid" style={{ marginTop: 10 }}>
                  <Input
                    label={t("toolsPattern")}
                    value={regexPattern}
                    onChange={(e) => {
                      setRegexPattern(e.currentTarget.value);
                      setRegexResult(null);
                      setRegexApplied(null);
                    }}
                  />
                  <Input
                    label={t("toolsReplacement")}
                    value={regexReplacement}
                    onChange={(e) => {
                      setRegexReplacement(e.currentTarget.value);
                      setRegexResult(null);
                      setRegexApplied(null);
                    }}
                  />
                </div>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button
                    onClick={() => void previewRegex()}
                    disabled={!regexPattern || regexBusy !== null}
                  >
                    {regexBusy === "preview" ? <Spinner /> : null} {t("toolsPreview")}
                  </Button>
                  <Button
                    variant="primary"
                    onClick={() => setRegexConfirmOpen(true)}
                    disabled={!regexResult || regexResult.replacement_count === 0 || regexBusy !== null}
                  >
                    {t("toolsApply")}
                  </Button>
                </div>
                {regexError ? <p className="error-text" style={{ marginTop: 8 }}>{regexError}</p> : null}
                {regexResult ? (
                  <>
                    <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                      {regexResult.matches.length} {t("toolsMatches")} ·{" "}
                      {regexResult.replacement_count} {t("toolsReplacements")}
                    </p>
                    {regexResult.matches.length === 0 ? (
                      <p className="muted" style={{ fontSize: 13, marginTop: 4 }}>
                        {t("toolsNoMatches")}
                      </p>
                    ) : (
                      <table className="data-table" style={{ marginTop: 6 }}>
                        <thead>
                          <tr>
                            <th>{t("inspectLintLine")}</th>
                            <th>{t("toolsMatched")}</th>
                            <th>{t("toolsLineText")}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {regexResult.matches.slice(0, 20).map((m, i) => (
                            <tr key={i}>
                              <td>{m.line}:{m.column}</td>
                              <td className="mono">{m.matched}</td>
                              <td className="mono">{m.line_text}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                    <h3 className="card-title" style={{ marginTop: 12 }}>{t("toolsPreview")}</h3>
                    <pre className="mono-block" style={{ marginTop: 6, whiteSpace: "pre-wrap" }}>
                      {regexResult.preview}
                    </pre>
                  </>
                ) : null}
                {regexApplied ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                    {t("toolsApplied")} {regexApplied.replacements} {t("toolsReplacements")} ·{" "}
                    <span className="path">{regexApplied.output_path}</span>
                  </p>
                ) : null}

                <h3 className="card-title" style={{ marginTop: 20 }}>{t("toolsMetadata")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("toolsMetadataHint")}</p>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button onClick={() => void previewMetadata()} disabled={metaBusy !== null}>
                    {metaBusy === "preview" ? <Spinner /> : null} {t("toolsPreview")}
                  </Button>
                </div>
                {metaError ? <p className="error-text" style={{ marginTop: 8 }}>{metaError}</p> : null}
                {metaPreview ? (
                  <>
                    {metaPreview.items.length === 0 ? (
                      <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                        {t("toolsMetadataEmpty")}
                      </p>
                    ) : (
                      <table className="data-table" style={{ marginTop: 10 }}>
                        <thead>
                          <tr>
                            <th>{t("inspectLintRule")}</th>
                            <th>{t("editorKey")}</th>
                            <th>{t("editorValue")}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {metaPreview.items.map((item, i) => (
                            <tr key={i}>
                              <td>{item.kind}</td>
                              <td className="mono">{item.key}</td>
                              <td>{item.value}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                    {metaPreview.would_remove_frontmatter ? (
                      <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                        {t("toolsMetadataFrontmatter")}
                      </p>
                    ) : null}
                    {metaPreview.redact_report ? (
                      <pre className="mono-block" style={{ marginTop: 8 }}>
                        {metaPreview.redact_report}
                      </pre>
                    ) : null}
                    <div className="field" style={{ marginTop: 12 }}>
                      <span className="field-label">{t("toolsMetadataOutput")}</span>
                      <div className="row-wrap">
                        <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {metaOutput ?? t("commonChooseFile")}
                        </span>
                        <Button
                          size="sm"
                          onClick={() => {
                            pickSaveFile(undefined)
                              .then((p) => {
                                if (p) setMetaOutput(p);
                              })
                              .catch((err: unknown) => pushToast(errMessage(err), "error"));
                          }}
                        >
                          {t("commonBrowse")}
                        </Button>
                      </div>
                    </div>
                    <div className="row-wrap" style={{ marginTop: 12 }}>
                      <Button
                        variant="primary"
                        onClick={() => void stripMetadata()}
                        disabled={!metaOutput || metaBusy !== null || samePath(metaOutput, path)}
                        reason={metaOutput && samePath(metaOutput, path) ? t("inspectOutputSameAsInput") : undefined}
                      >
                        {metaBusy === "strip" ? <Spinner /> : null} {t("toolsMetadataStrip")}
                      </Button>
                    </div>
                  </>
                ) : null}
                {metaStripped ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                    {t("toolsMetadataStripped")} {t("toolsMetadataRemoved")}:{" "}
                    {metaStripped.removed.length > 0 ? metaStripped.removed.join(", ") : "—"} ·{" "}
                    <span className="path">{metaStripped.output_path}</span>
                  </p>
                ) : null}

                <h3 className="card-title" style={{ marginTop: 20 }}>{t("redactTitle")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("redactHint")}</p>
                <fieldset style={{ border: "none", marginTop: 12, padding: 0 }}>
                  <legend className="field-label">{t("redactProfile")}</legend>
                  {(
                    [
                      ["all", "redactProfileAll", "redactProfileAllHint"],
                      ["pii", "redactProfilePii", "redactProfilePiiHint"],
                      ["secrets", "redactProfileSecrets", "redactProfileSecretsHint"],
                      ["metadata", "redactProfileMetadata", "redactProfileMetadataHint"],
                    ] as const
                  ).map(([value, labelKey, hintKey]) => (
                    <label key={value} className="checkbox-row">
                      <input
                        type="radio"
                        name="redact-profile"
                        value={value}
                        checked={redactProfile === value}
                        onChange={() => {
                          setRedactProfile(value);
                          setRedactResult(null);
    setRedactPreviewed(false);
                        }}
                      />
                      <span>
                        <span style={{ display: "block", fontWeight: 500 }}>{t(labelKey)}</span>
                        <span className="field-hint">{t(hintKey)}</span>
                      </span>
                    </label>
                  ))}
                </fieldset>
                <div className="form-grid" style={{ marginTop: 12 }}>
                  <div>
                    <Input
                      label={t("redactTerms")}
                      hint={t("redactTermsHint")}
                      placeholder={t("redactTermPlaceholder")}
                      value={redactTermInput}
                      onChange={(e) => setRedactTermInput(e.currentTarget.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          addChip(redactTermInput, redactTerms, setRedactTerms, () =>
                            setRedactTermInput(""),
                          );
                        }
                      }}
                    />
                    <div className="row-wrap" style={{ marginTop: 8 }}>
                      <Button
                        size="sm"
                        disabled={!redactTermInput.trim()}
                        onClick={() =>
                          addChip(redactTermInput, redactTerms, setRedactTerms, () =>
                            setRedactTermInput(""),
                          )
                        }
                      >
                        {t("redactAdd")}
                      </Button>
                      {redactTerms.map((term) => (
                        <span key={term} className="pill pill-muted">
                          <span dir="auto">{term}</span>
                          <button
                            type="button"
                            aria-label={`${t("redactRemove")}: ${term}`}
                            style={{ background: "none", border: "none", cursor: "pointer", color: "inherit" }}
                            onClick={() => {
                              setRedactTerms(redactTerms.filter((x) => x !== term));
                              setRedactResult(null);
    setRedactPreviewed(false);
                            }}
                          >
                            ×
                          </button>
                        </span>
                      ))}
                    </div>
                  </div>
                  <div>
                    <Input
                      label={t("redactPatterns")}
                      hint={t("redactPatternsHint")}
                      placeholder={t("redactPatternPlaceholder")}
                      value={redactPatternInput}
                      onChange={(e) => setRedactPatternInput(e.currentTarget.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          addChip(redactPatternInput, redactPatterns, setRedactPatterns, () =>
                            setRedactPatternInput(""),
                          );
                        }
                      }}
                    />
                    <div className="row-wrap" style={{ marginTop: 8 }}>
                      <Button
                        size="sm"
                        disabled={!redactPatternInput.trim()}
                        onClick={() =>
                          addChip(redactPatternInput, redactPatterns, setRedactPatterns, () =>
                            setRedactPatternInput(""),
                          )
                        }
                      >
                        {t("redactAdd")}
                      </Button>
                      {redactPatterns.map((pattern) => (
                        <span key={pattern} className="pill pill-muted mono">
                          <span dir="ltr">{pattern}</span>
                          <button
                            type="button"
                            aria-label={`${t("redactRemove")}: ${pattern}`}
                            style={{ background: "none", border: "none", cursor: "pointer", color: "inherit" }}
                            onClick={() => {
                              setRedactPatterns(redactPatterns.filter((x) => x !== pattern));
                              setRedactResult(null);
    setRedactPreviewed(false);
                            }}
                          >
                            ×
                          </button>
                        </span>
                      ))}
                    </div>
                  </div>
                </div>
                <div style={{ marginTop: 12, display: "grid", gap: 8 }}>
                  <Checkbox
                    label={t("redactIgnoreCase")}
                    checked={redactIgnoreCase}
                    onChange={(v) => {
                      setRedactIgnoreCase(v);
                      setRedactResult(null);
    setRedactPreviewed(false);
                    }}
                  />
                  <Checkbox
                    label={t("redactScrubMetadata")}
                    hint={t("redactScrubMetadataHint")}
                    checked={redactScrub}
                    onChange={(v) => {
                      setRedactScrub(v);
                      setRedactResult(null);
    setRedactPreviewed(false);
                    }}
                  />
                  <Checkbox
                    label={t("redactVerify")}
                    hint={
                      redactOutput ? t("redactVerifyHint") : t("redactVerifyPreviewHint")
                    }
                    checked={redactVerify}
                    disabled={!redactOutput}
                    onChange={setRedactVerify}
                  />
                </div>
                <div className="field" style={{ marginTop: 12 }}>
                  <span className="field-label">{t("toolsMetadataOutput")}</span>
                  <div className="row-wrap">
                    <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {redactOutput ?? t("commonChooseFile")}
                    </span>
                    <Button
                      size="sm"
                      onClick={() => {
                        pickSaveFile(undefined)
                          .then((picked) => {
                            if (picked) setRedactOutput(picked);
                          })
                          .catch((err: unknown) => pushToast(errMessage(err), "error"));
                      }}
                    >
                      {t("commonBrowse")}
                    </Button>
                  </div>
                </div>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button onClick={() => void previewRedact()} disabled={redactBusy !== null}>
                    {redactBusy === "preview" ? <Spinner /> : null} {t("redactPreview")}
                  </Button>
                  <Button
                    variant="primary"
                    onClick={() => setRedactConfirmOpen(true)}
                    disabled={
                      !redactOutput ||
                      redactBusy !== null ||
                      !redactPreviewed ||
                      samePath(redactOutput, path)
                    }
                    reason={
                      !redactOutput
                        ? t("redactChooseOutputFirst")
                        : samePath(redactOutput, path)
                          ? t("inspectOutputSameAsInput")
                          : !redactPreviewed
                            ? t("redactPreviewFirst")
                            : undefined
                    }
                  >
                    {redactBusy === "write" ? <Spinner /> : null} {t("redactWrite")}
                  </Button>
                  {!redactOutput ? (
                    <span className="field-hint">{t("redactChooseOutputFirst")}</span>
                  ) : !redactPreviewed ? (
                    <span className="field-hint">{t("redactPreviewFirst")}</span>
                  ) : null}
                </div>
                {redactError ? (
                  <p className="error-text" style={{ marginTop: 8 }} role="alert">
                    {redactError}
                  </p>
                ) : null}
                <div aria-live="polite">
                  {redactResult?.report?.verification &&
                  !redactResult.report.verification.passed ? (
                    <div className="banner banner-error" role="alert" style={{ marginTop: 12 }}>
                      <div className="banner-body">
                        <div className="banner-title">{t("redactVerifyFailed")}</div>
                        <ul style={{ marginTop: 6, paddingInlineStart: 18, fontSize: 13 }}>
                          {redactResult.report.verification.leaks.map((leak, i) => (
                            <li key={i}>
                              {t("redactVerifyLeak")}:{" "}
                              <span className="mono" dir="ltr">
                                {leak.category}
                              </span>{" "}
                              · <span className="mono" dir="ltr">{leak.location}</span> —{" "}
                              {leak.detail}
                            </li>
                          ))}
                        </ul>
                      </div>
                    </div>
                  ) : null}
                  {redactResult?.report?.verification?.passed ? (
                    <div className="banner banner-success" style={{ marginTop: 12 }}>
                      <div className="banner-body">
                        <p>{t("redactVerifyPassed")}</p>
                      </div>
                    </div>
                  ) : null}
                  {redactResult ? (
                    redactResult.report ? (
                      <>
                        {Object.keys(redactResult.report.counts).length === 0 &&
                        redactResult.report.metadata_keys.length === 0 ? (
                          <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                            {t("redactNothing")}
                          </p>
                        ) : (
                          <table
                            className="data-table"
                            style={{ marginTop: 10, fontVariantNumeric: "tabular-nums" }}
                          >
                            <thead>
                              <tr>
                                <th>{t("redactCategory")}</th>
                                <th>{t("redactCount")}</th>
                              </tr>
                            </thead>
                            <tbody>
                              {Object.entries(redactResult.report.counts).map(
                                ([category, count]) => (
                                  <tr key={category}>
                                    <td className="mono" dir="ltr">
                                      {category}
                                    </td>
                                    <td>{count}</td>
                                  </tr>
                                ),
                              )}
                              {redactResult.report.metadata_keys.length > 0 ? (
                                <tr>
                                  <td>
                                    {t("redactMetadataKeysFound")}:{" "}
                                    <span className="mono" dir="ltr">
                                      {redactResult.report.metadata_keys.join(", ")}
                                    </span>
                                  </td>
                                  <td>{redactResult.report.metadata_keys.length}</td>
                                </tr>
                              ) : null}
                              {(
                                [
                                  ["redactExifImages", redactResult.report.exif_images],
                                  ["redactOtherImages", redactResult.report.other_scrubbed_images],
                                  ["redactSkippedImages", redactResult.report.skipped_images],
                                  ["redactComments", redactResult.report.comments],
                                ] as const
                              )
                                .filter(([, n]) => n > 0)
                                .map(([key, n]) => (
                                  <tr key={key}>
                                    <td>{t(key)}</td>
                                    <td>{n}</td>
                                  </tr>
                                ))}
                            </tbody>
                          </table>
                        )}
                        {redactResult.output_path ? (
                          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                            {t("redactWritten")}{" "}
                            <span className="path">{redactResult.output_path}</span>
                          </p>
                        ) : null}
                      </>
                    ) : (
                      <>
                        <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                          {t("redactRawFallback")}
                        </p>
                        <pre className="mono-block" style={{ marginTop: 6 }}>
                          {redactResult.raw}
                        </pre>
                      </>
                    )
                  ) : null}
                </div>

                <h3 className="card-title" style={{ marginTop: 20 }}>{t("toolsSanitize")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("toolsSanitizeHint")}</p>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button onClick={() => void previewSanitize()} disabled={sanBusy !== null}>
                    {sanBusy === "preview" ? <Spinner /> : null} {t("toolsPreview")}
                  </Button>
                  <Button
                    variant="primary"
                    onClick={() => setSanConfirmOpen(true)}
                    disabled={!sanResult || !sanResult.changed || sanBusy !== null}
                  >
                    {sanBusy === "apply" ? <Spinner /> : null} {t("toolsSanitizeApply")}
                  </Button>
                </div>
                {sanError ? <p className="error-text" style={{ marginTop: 8 }}>{sanError}</p> : null}
                {sanResult ? (
                  sanResult.removed.length === 0 ? (
                    <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                      {t("toolsSanitizeEmpty")}
                    </p>
                  ) : (
                    <>
                      <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
                        {t("toolsSanitizeRemoved")}:
                      </p>
                      <ul style={{ marginTop: 6, paddingInlineStart: 18, fontSize: 13, color: "var(--text-secondary)" }}>
                        {sanResult.removed.map((r, i) => (
                          <li key={i} className="mono">{r}</li>
                        ))}
                      </ul>
                      <pre className="mono-block" style={{ marginTop: 8, whiteSpace: "pre-wrap" }}>
                        {sanResult.sanitized}
                      </pre>
                    </>
                  )
                ) : null}
              </section>
            </>
          )}
        </>
      )}

      <Modal
        open={regexConfirmOpen}
        title={t("toolsApply")}
        onClose={() => setRegexConfirmOpen(false)}
        footer={
          <>
            <Button onClick={() => setRegexConfirmOpen(false)}>{t("commonCancel")}</Button>
            <Button variant="primary" onClick={() => void applyRegex()} disabled={regexBusy !== null}>
              {regexBusy === "apply" ? <Spinner /> : null} {t("commonConfirm")}
            </Button>
          </>
        }
      >
        <p>
          {regexResult
            ? `${regexResult.replacement_count} ${t("toolsReplacements")} — ${t("toolsPreview")}:`
            : ""}
        </p>
        {regexResult ? (
          <pre className="mono-block" style={{ marginTop: 8, whiteSpace: "pre-wrap" }}>
            {regexResult.preview}
          </pre>
        ) : null}
      </Modal>

      <Modal
        open={sanConfirmOpen}
        title={t("toolsSanitizeApply")}
        onClose={() => setSanConfirmOpen(false)}
        footer={
          <>
            <Button onClick={() => setSanConfirmOpen(false)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => void applySanitize()}
              disabled={sanBusy !== null}
            >
              {sanBusy === "apply" ? <Spinner /> : null} {t("commonConfirm")}
            </Button>
          </>
        }
      >
        <p>{t("toolsSanitizeConfirmBody")}</p>
        {sanResult && sanResult.removed.length > 0 ? (
          <ul style={{ marginTop: 8, paddingInlineStart: 18, fontSize: 13 }}>
            {sanResult.removed.map((r, i) => (
              <li key={i} className="mono">{r}</li>
            ))}
          </ul>
        ) : null}
      </Modal>

      <Modal
        open={redactConfirmOpen}
        title={t("redactWriteTitle")}
        onClose={() => setRedactConfirmOpen(false)}
        footer={
          <>
            <Button onClick={() => setRedactConfirmOpen(false)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => void writeRedact()}
              disabled={!redactOutput || redactBusy !== null || !redactPreviewed}
              reason={!redactOutput ? t("redactChooseOutputFirst") : undefined}
            >
              {redactBusy === "write" ? <Spinner /> : null} {t("commonConfirm")}
            </Button>
          </>
        }
      >
        <p>{t("redactWriteBody")}</p>
        <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
          {t("redactProfile")}: <span className="mono" dir="ltr">{redactProfile}</span>
          {redactOutput ? (
            <>
              {" · "}
              <span className="path">{redactOutput}</span>
            </>
          ) : null}
          {redactVerify ? (
            <>
              {" · "}
              {t("redactVerify")}
            </>
          ) : null}
        </p>
        {redactResult?.report ? (
          <table
            className="data-table"
            style={{ marginTop: 10, fontVariantNumeric: "tabular-nums" }}
          >
            <tbody>
              {Object.entries(redactResult.report.counts).map(([category, count]) => (
                <tr key={category}>
                  <td className="mono" dir="ltr">
                    {category}
                  </td>
                  <td>{count}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </Modal>
    </div>
  );
}
