import { useState } from "react";
import {
  api,
  errMessage,
  wordCount,
  type DocumentLinksResult,
  type ExtractAssetsResult,
  type InspectResult,
  type LintResult,
  type MetadataPreview,
  type MetadataStripResult,
  type RegexApplyResult,
  type RegexPreviewResult,
  type SanitizeResult,
} from "../api";
import { pickFile, pickFolder, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Input } from "../components/Input";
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
  const [formatted, setFormatted] = useState<{ formatted: string; changed: boolean } | null>(null);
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
    try {
      const [insp, lintRes, fmt, text] = await Promise.all([
        api.inspectDocument(filePath),
        api.lintDocument(filePath),
        api.formatPreview(filePath),
        api.readTextFile(filePath),
      ]);
      setInspect(insp);
      setLint(lintRes);
      setFormatted(fmt);
      setOriginal(text.content);
      setStatusInfo({ format: insp.format, wordCount: wordCount(text.content) });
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
      setRegexApplied(result);
      pushToast(t("toolsApplied"), "success");
      void run(path);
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
    if (!path || !metaOutput) return;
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
    if (!path) return;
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
                <h2 className="card-title" style={{ marginTop: 16 }}>
                  {t("inspectMetadataKeys")}
                </h2>
                {inspect && inspect.metadata_keys.length > 0 ? (
                  <div className="row-wrap" style={{ marginTop: 8 }}>
                    {inspect.metadata_keys.map((k) => (
                      <span key={k} className="pill pill-muted mono">
                        {k}
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="muted" style={{ fontSize: 13, marginTop: 6 }}>
                    {t("inspectNoMetadata")}
                  </p>
                )}
                {inspect && inspect.extensions.length > 0 ? (
                  <>
                    <h2 className="card-title" style={{ marginTop: 16 }}>
                      {t("inspectExtensions")} ({inspect.extensions.length})
                    </h2>
                    <p className="muted mono" style={{ fontSize: 12, marginTop: 6 }}>
                      {inspect.extensions.join(" ")}
                    </p>
                  </>
                ) : null}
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
                  <>
                    <h2 className="card-title" style={{ marginTop: 16 }}>
                      {t("inspectRaw")}
                    </h2>
                    <pre className="mono-block" style={{ marginTop: 6 }}>
                      {inspect.raw}
                    </pre>
                  </>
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
                <h2 className="card-title">{t("inspectLint")}</h2>
                {!lint || lint.diagnostics.length === 0 ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 6 }}>
                    {t("inspectLintEmpty")}
                  </p>
                ) : (
                  <table className="data-table" style={{ marginTop: 6 }}>
                    <thead>
                      <tr>
                        <th>{t("inspectLintSeverity")}</th>
                        <th>{t("inspectLintRule")}</th>
                        <th>{t("inspectLintMessage")}</th>
                        <th>{t("inspectLintLine")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {lint.diagnostics.map((d, i) => (
                        <tr key={i}>
                          <td>{d.severity}</td>
                          <td className="mono">{d.rule}</td>
                          <td>{d.message}</td>
                          <td>{d.line ?? "—"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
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
                {formatted && !formatted.changed ? (
                  <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                    {t("inspectUnchanged")}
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
                    onChange={(e) => setRegexPattern(e.currentTarget.value)}
                  />
                  <Input
                    label={t("toolsReplacement")}
                    value={regexReplacement}
                    onChange={(e) => setRegexReplacement(e.currentTarget.value)}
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
                        disabled={!metaOutput || metaBusy !== null}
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

                <h3 className="card-title" style={{ marginTop: 20 }}>{t("toolsSanitize")}</h3>
                <p className="card-sub" style={{ marginTop: 4 }}>{t("toolsSanitizeHint")}</p>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button onClick={() => void previewSanitize()} disabled={sanBusy !== null}>
                    {sanBusy === "preview" ? <Spinner /> : null} {t("toolsPreview")}
                  </Button>
                  <Button
                    variant="primary"
                    onClick={() => void applySanitize()}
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
    </div>
  );
}
