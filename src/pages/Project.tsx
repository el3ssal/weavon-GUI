import { useEffect, useMemo, useState } from "react";
import {
  api,
  errMessage,
  jobErrorMessage,
  isTerminalJob,
  pollJob,
  type Job,
  type ProjectBuildRequest,
  type ProjectBuildResult,
  type ProjectInfo,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFiles, pickFolder } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { Disclosure } from "../components/Disclosure";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Checkbox, Input } from "../components/Input";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconAlert, IconCheck, IconFolder } from "../components/icons";

type Mode = "book" | "profile" | "batch";

const FALLBACK_TARGETS = ["pdf", "epub", "docx", "html"];
const BATCH_FORMATS = ["html", "pdf", "docx", "epub", "odt", "markdown", "latex", "plain"];

/**
 * Project build (item 10): open a project folder, review its
 * weavon.yaml (profiles / targets / chapters / dangerous keys —
 * parsed by this app, never by running the engine on an untrusted
 * config), grant explicit trust bound to the file's exact content,
 * then build a multi-target book or a profile batch. Without
 * trust only the plain batch mode runs, with --no-config, exactly
 * as before this page existed.
 */
export function Project() {
  const { pushToast, setActiveJobs } = useApp();
  const { t } = useI18n();

  const [info, setInfo] = useState<ProjectInfo | null>(null);
  const [inspecting, setInspecting] = useState(false);
  const [mode, setMode] = useState<Mode>("book");
  const [selectedTargets, setSelectedTargets] = useState<string[]>([]);
  const [profile, setProfile] = useState("");
  const [inputs, setInputs] = useState<string[]>([]);
  const [outputDir, setOutputDir] = useState<string | null>(null);
  const [toFormat, setToFormat] = useState("html");
  const [standalone, setStandalone] = useState(false);
  const [keepGoing, setKeepGoing] = useState(true);
  const [jobs, setJobs] = useState("");
  const [cacheMode, setCacheMode] = useState("default");
  const [cacheDir, setCacheDir] = useState<string | null>(null);
  const [cleanOutput, setCleanOutput] = useState(false);
  const [cleanMarkup, setCleanMarkup] = useState(false);
  const [mainContent, setMainContent] = useState(false);
  const [emitLlms, setEmitLlms] = useState(false);
  const [verbose, setVerbose] = useState(false);

  const [job, setJob] = useState<Job | null>(null);
  const [result, setResult] = useState<ProjectBuildResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const running = job !== null && !isTerminalJob(job);
  const busy = inspecting || running;
  const trusted = info?.trust_state === "trusted";
  const hasConfig = info?.config_path != null;

  useEffect(() => {
    setActiveJobs(running ? 1 : 0);
  }, [running, setActiveJobs]);

  const applyInfo = (next: ProjectInfo) => {
    setInfo(next);
    setSelectedTargets(next.targets.length > 0 ? next.targets : FALLBACK_TARGETS);
    setProfile(next.profiles[0]?.name ?? "");
    if (!outputDir) {
      const sep = next.project_dir.includes("\\") ? "\\" : "/";
      setOutputDir(`${next.project_dir}${sep}dist`);
    }
    if (next.config_path && next.chapters.length > 0) {
      setMode("book");
    } else if (next.config_path && next.profiles.length > 0) {
      setMode("profile");
    } else if (!next.config_path) {
      setMode("batch");
    }
  };

  const inspect = async (path: string) => {
    setInspecting(true);
    setError(null);
    try {
      applyInfo(await api.inspectProject(path));
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setInspecting(false);
    }
  };

  const chooseFolder = async () => {
    const folder = await pickFolder();
    if (folder) await inspect(folder);
  };

  const chooseYaml = async () => {
    const file = await pickFile([{ name: "YAML", extensions: ["yaml", "yml"] }]);
    if (file) await inspect(file);
  };

  const setTrust = async (grant: boolean) => {
    if (!info?.config_path) return;
    setInspecting(true);
    setError(null);
    try {
      setInfo(await api.setProjectTrust(info.config_path, grant));
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setInspecting(false);
    }
  };

  const chooseInputs = async () => {
    const files = await pickFiles();
    if (files.length > 0) setInputs(files);
  };

  const targetOptions = useMemo(() => {
    const declared = info?.targets ?? [];
    return declared.length > 0 ? declared : FALLBACK_TARGETS;
  }, [info]);

  const toggleTarget = (target: string, on: boolean) => {
    setSelectedTargets((prev) =>
      on ? [...prev, target] : prev.filter((x) => x !== target),
    );
  };

  const blockReason = !info
    ? t("projectNeedProject")
    : mode !== "batch" && !trusted
      ? t("projectNeedTrust")
      : mode === "book" && selectedTargets.length === 0
        ? t("projectNeedTargets")
        : mode !== "book" && inputs.length === 0
          ? t("projectNeedInputs")
          : !outputDir
            ? t("projectNeedOutput")
            : cacheMode === "dir" && !cacheDir
              ? t("projectChooseCacheDir")
              : null;

  const run = async () => {
    if (!info || !outputDir || blockReason) return;
    setError(null);
    setResult(null);
    const jobsNumber = jobs.trim() === "" ? null : Number(jobs);
    const req: ProjectBuildRequest = {
      project_dir: info.project_dir,
      config_path: mode === "batch" ? null : info.config_path,
      mode,
      inputs: mode === "book" ? [] : inputs,
      targets: mode === "book" ? selectedTargets : [],
      profile: mode === "profile" ? profile : null,
      output_dir: outputDir,
      to_format: mode === "book" ? null : toFormat,
      standalone: mode !== "book" && standalone,
      keep_going: keepGoing,
      jobs: jobsNumber != null && Number.isFinite(jobsNumber) ? jobsNumber : null,
      cache_mode: cacheMode,
      cache_dir: cacheMode === "dir" ? cacheDir : null,
      clean_output: cleanOutput,
      clean_markup: mode !== "book" && cleanMarkup,
      main_content: mode !== "book" && mainContent,
      emit_llms_txt: mode !== "book" && emitLlms,
      verbose,
    };
    try {
      const submitted = await api.submitProjectBuild(req);
      setJob(submitted);
      const done = await pollJob(submitted.id, { onUpdate: setJob });
      if (done.result_json) {
        try {
          setResult(JSON.parse(done.result_json) as ProjectBuildResult);
        } catch {
          setResult(null);
        }
      }
      if (done.status === "succeeded") {
        pushToast(t("projectDone"), "success");
      } else if (done.status === "failed") {
        setError(done.error ? jobErrorMessage(done.error) : t("projectPartial"));
      }
      // Trust state may have flipped if the file changed mid-build.
      if (info.config_path) {
        setInfo(await api.inspectProject(info.config_path));
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const cancel = async () => {
    if (job) await api.cancelJob(job.id).catch(() => undefined);
  };

  const trustLabel = !info
    ? null
    : info.trust_state === "trusted"
      ? t("projectTrustStateTrusted")
      : info.trust_state === "changed"
        ? t("projectTrustStateChanged")
        : t("projectTrustStateUntrusted");

  return (
    <div className="page page-wide">
      <div className="page-header">
        <h1>{t("projectTitle")}</h1>
        <p>{t("projectSubtitle")}</p>
      </div>

      <section className="card">
        <h2 className="card-title">
          <span dir="ltr">1.</span> {t("projectOpen")}
        </h2>
        <p className="card-sub" style={{ marginTop: 4 }}>
          {t("projectOpenHint")}
        </p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void chooseFolder()} disabled={busy}>
            <IconFolder /> {t("projectChooseFolder")}
          </Button>
          <Button onClick={() => void chooseYaml()} disabled={busy}>
            {t("projectChooseYaml")}
          </Button>
          {inspecting ? <Spinner /> : null}
        </div>

        {!info ? (
          <div style={{ marginTop: 12 }}>
            <EmptyState title={t("projectNoProject")} hint={t("projectNoProjectHint")} />
          </div>
        ) : (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("projectOpen")}</dt>
              <dd className="path" dir="ltr">
                {info.project_dir}
              </dd>
              {info.config_path ? (
                <>
                  <dt>{t("projectConfigFile")}</dt>
                  <dd className="path" dir="ltr">
                    {info.config_path}
                  </dd>
                </>
              ) : null}
              {info.title ? (
                <>
                  <dt>{t("projectBookTitle")}</dt>
                  <dd>{info.title}</dd>
                </>
              ) : null}
            </dl>
            {info.config_in_parent ? (
              <div className="banner banner-warning" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <p>{t("projectConfigInParent")}</p>
                </div>
              </div>
            ) : null}
            {!hasConfig ? (
              <div className="banner" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <div className="banner-title">{t("projectNoConfig")}</div>
                  <p>{t("projectNoConfigHint")}</p>
                </div>
              </div>
            ) : (
              <>
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
                    gap: 16,
                    marginTop: 16,
                  }}
                >
                  <div>
                    <h3 className="section-title">
                      {t("projectChapters")}{" "}
                      <span dir="ltr">({info.chapters.length})</span>
                    </h3>
                    {info.chapters.length === 0 ? (
                      <p className="card-sub">{t("projectNoChapters")}</p>
                    ) : (
                      <ul className="outline-list" dir="ltr">
                        {info.chapters.map((chapter) => (
                          <li key={chapter} className="path">
                            {chapter}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                  <div>
                    <h3 className="section-title">{t("projectTargets")}</h3>
                    {info.targets.length === 0 ? (
                      <p className="card-sub">{t("projectNoTargets")}</p>
                    ) : (
                      <div className="row-wrap">
                        {info.targets.map((target) => (
                          <span key={target} className="pill pill-info" dir="ltr">
                            {target}
                          </span>
                        ))}
                      </div>
                    )}
                    <h3 className="section-title" style={{ marginTop: 16 }}>
                      {t("projectProfiles")}
                    </h3>
                    {info.profiles.length === 0 ? (
                      <p className="card-sub">{t("projectNoProfiles")}</p>
                    ) : (
                      <ul className="outline-list">
                        {info.profiles.map((p) => (
                          <li key={p.name}>
                            <strong dir="ltr">{p.name}</strong>{" "}
                            <span className="card-sub">
                              {t("projectProfileKeys")}{" "}
                              <span dir="ltr">{p.keys.join(", ") || "—"}</span>
                            </span>
                            {p.dangerous_keys.length > 0 ? (
                              <span className="pill pill-warning" dir="ltr">
                                {p.dangerous_keys.join(", ")}
                              </span>
                            ) : null}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                </div>
                {info.unknown_keys.length > 0 ? (
                  <p className="card-sub" style={{ marginTop: 12 }}>
                    {t("projectUnknownKeys")}:{" "}
                    <span dir="ltr">{info.unknown_keys.join(", ")}</span>
                  </p>
                ) : null}
                {info.parse_warnings.map((warning) => (
                  <p key={warning} className="card-sub" style={{ marginTop: 4 }}>
                    {t("projectParseWarnings")}: {warning}
                  </p>
                ))}
                {info.config_text ? (
                  <div style={{ marginTop: 12 }}>
                    <Disclosure title={t("projectConfigFile")}>
                      <pre className="mono-block" dir="ltr">
                        {info.config_text}
                      </pre>
                      {info.config_truncated ? (
                        <p className="card-sub">{t("projectConfigTruncated")}</p>
                      ) : null}
                    </Disclosure>
                  </div>
                ) : null}
              </>
            )}
          </>
        )}
      </section>

      {info && hasConfig ? (
        <section className="card" aria-live="polite">
          <h2 className="card-title">
            <span dir="ltr">2.</span> {t("projectTrustTitle")}
          </h2>
          <p className="card-sub" style={{ marginTop: 4 }}>
            {t("projectTrustIntro")}
          </p>
          <p className="card-sub" style={{ marginTop: 4 }}>
            {t("projectConfigPickerTrust")}
          </p>
          <div className="row-wrap" style={{ marginTop: 12 }}>
            {trusted ? <IconCheck /> : <IconAlert />}
            <strong>{trustLabel}</strong>
            {info.config_sha256 ? (
              <span className="card-sub" dir="ltr">
                SHA-256 {info.config_sha256.slice(0, 16)}…
              </span>
            ) : null}
          </div>
          <h3 className="section-title" style={{ marginTop: 16 }}>
            {t("projectDangerousKeys")}{" "}
            <span dir="ltr">({info.dangerous_keys.length})</span>
          </h3>
          {info.dangerous_keys.length === 0 ? (
            <p className="card-sub">{t("projectNoDangerous")}</p>
          ) : (
            <ul className="outline-list">
              {info.dangerous_keys.map((d, index) => (
                <li key={`${d.scope}-${d.key}-${index}`}>
                  <span className="pill pill-warning" dir="ltr">
                    {d.key}
                  </span>{" "}
                  <span className="card-sub" dir="ltr">
                    {d.scope}
                    {d.value_preview ? ` = ${d.value_preview}` : ""}
                  </span>
                </li>
              ))}
            </ul>
          )}
          <div className="row-wrap" style={{ marginTop: 16 }}>
            {!trusted ? (
              <Button
                variant="primary"
                onClick={() => void setTrust(true)}
                disabled={busy}
              >
                {t("projectTrustGrant")}
              </Button>
            ) : (
              <Button onClick={() => void setTrust(false)} disabled={busy}>
                {t("projectTrustRevoke")}
              </Button>
            )}
          </div>
        </section>
      ) : null}

      <section className="card">
        <h2 className="card-title">
          <span dir="ltr">{info && hasConfig ? "3." : "2."}</span>{" "}
          {t("projectBuildTitle")}
        </h2>
        <div className="row-wrap" style={{ marginTop: 12 }} role="radiogroup">
          {(
            [
              ["book", t("projectModeBook"), t("projectModeBookHint")],
              ["profile", t("projectModeProfile"), t("projectModeProfileHint")],
              ["batch", t("projectModeBatch"), t("projectModeBatchHint")],
            ] as [Mode, string, string][]
          ).map(([value, label, hint]) => (
            <Button
              key={value}
              variant={mode === value ? "primary" : undefined}
              onClick={() => setMode(value)}
              disabled={busy}
              reason={hint}
            >
              {label}
            </Button>
          ))}
        </div>
        <p className="card-sub" style={{ marginTop: 8 }}>
          {mode === "book"
            ? t("projectModeBookHint")
            : mode === "profile"
              ? t("projectModeProfileHint")
              : t("projectModeBatchHint")}
        </p>

        {mode === "book" ? (
          <div style={{ marginTop: 16 }}>
            <h3 className="section-title">{t("projectSelectTargets")}</h3>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              {targetOptions.map((target) => (
                <Checkbox
                  key={target}
                  label={target.toUpperCase()}
                  checked={selectedTargets.includes(target)}
                  onChange={(on) => toggleTarget(target, on)}
                  disabled={busy}
                />
              ))}
            </div>
            {selectedTargets.includes("pdf") ? (
              <div className="banner" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <p>{t("projectBookFontNote")}</p>
                </div>
              </div>
            ) : null}
          </div>
        ) : (
          <div style={{ marginTop: 16 }}>
            {mode === "profile" ? (
              <Select
                label={t("projectSelectProfile")}
                value={profile}
                options={(info?.profiles ?? []).map((p) => ({
                  value: p.name,
                  label: p.name,
                }))}
                onChange={(e) => setProfile(e.currentTarget.value)}
                disabled={busy}
              />
            ) : null}
            <h3 className="section-title" style={{ marginTop: 12 }}>
              {t("projectInputs")}
            </h3>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button onClick={() => void chooseInputs()} disabled={busy}>
                {t("projectChooseInputs")}
              </Button>
            </div>
            {inputs.map((path) => (
              <FileRow key={path} path={path} />
            ))}
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))",
                gap: 16,
                marginTop: 16,
              }}
            >
              <Select
                label={t("projectToFormat")}
                value={toFormat}
                options={BATCH_FORMATS.map((f) => ({ value: f, label: f }))}
                onChange={(e) => setToFormat(e.currentTarget.value)}
                disabled={busy}
              />
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <Checkbox
                  label={t("projectStandalone")}
                  checked={standalone}
                  onChange={setStandalone}
                  disabled={busy}
                />
                <Checkbox
                  label={t("projectCleanMarkup")}
                  checked={cleanMarkup}
                  onChange={setCleanMarkup}
                  disabled={busy}
                />
                <Checkbox
                  label={t("projectMainContent")}
                  checked={mainContent}
                  onChange={setMainContent}
                  disabled={busy}
                />
                <Checkbox
                  label={t("projectEmitLlms")}
                  checked={emitLlms}
                  onChange={setEmitLlms}
                  disabled={busy}
                />
              </div>
            </div>
          </div>
        )}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
            gap: 16,
            marginTop: 16,
          }}
        >
          <div>
            <h3 className="section-title">{t("projectOutputDir")}</h3>
            <p className="card-sub" style={{ marginTop: 4 }}>
              {t("projectOutputHint")}
            </p>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button
                onClick={() =>
                  void pickFolder().then((folder) => {
                    if (folder) setOutputDir(folder);
                  })
                }
                disabled={busy}
              >
                {t("commonChooseFolder")}
              </Button>
              {outputDir ? (
                <Button
                  onClick={() =>
                    void api.revealInFolder(outputDir).catch((err) =>
                      pushToast(errMessage(err), "error"),
                    )
                  }
                  disabled={busy}
                >
                  <IconFolder /> {t("projectOpenOutput")}
                </Button>
              ) : null}
            </div>
            {outputDir ? (
              <p className="path" dir="ltr" style={{ marginTop: 8 }}>
                {outputDir}
              </p>
            ) : null}
          </div>
          <div>
            <Select
              label={t("projectCache")}
              hint={t("projectCacheHint")}
              value={cacheMode}
              options={[
                { value: "default", label: t("projectCacheDefault") },
                { value: "off", label: t("projectCacheOff") },
                { value: "dir", label: t("projectCacheDir") },
              ]}
              onChange={(e) => setCacheMode(e.currentTarget.value)}
              disabled={busy}
            />
            {cacheMode === "dir" ? (
              <div className="row-wrap" style={{ marginTop: 8 }}>
                <Button
                  size="sm"
                  onClick={() =>
                    void pickFolder().then((folder) => {
                      if (folder) setCacheDir(folder);
                    })
                  }
                  disabled={busy}
                >
                  {t("projectChooseCacheDir")}
                </Button>
                {cacheDir ? (
                  <span className="path" dir="ltr">
                    {cacheDir}
                  </span>
                ) : null}
              </div>
            ) : null}
            <Input
              label={t("projectJobs")}
              hint={t("projectJobsHint")}
              value={jobs}
              inputMode="numeric"
              dir="ltr"
              onChange={(e) => setJobs(e.currentTarget.value)}
              disabled={busy}
            />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Checkbox
              label={t("projectKeepGoing")}
              checked={keepGoing}
              onChange={setKeepGoing}
              disabled={busy}
            />
            <Checkbox
              label={t("projectCleanOutput")}
              hint={t("projectCleanOutputHint")}
              checked={cleanOutput}
              onChange={setCleanOutput}
              disabled={busy}
            />
            <Checkbox
              label={t("projectVerbose")}
              checked={verbose}
              onChange={setVerbose}
              disabled={busy}
            />
          </div>
        </div>

        <div className="row-wrap" style={{ marginTop: 16 }}>
          <Button
            variant="primary"
            onClick={() => void run()}
            disabled={blockReason !== null || busy}
            reason={blockReason ?? undefined}
          >
            {running ? <Spinner /> : null}{" "}
            {running ? t("projectRunning") : t("projectRun")}
          </Button>
          {running ? (
            <Button onClick={() => void cancel()}>{t("commonCancel")}</Button>
          ) : null}
          {job ? <StatusPill status={job.status} /> : null}
        </div>
        {blockReason && info ? (
          <p className="card-sub" style={{ marginTop: 8 }}>
            {blockReason}
          </p>
        ) : null}
        {error ? (
          <div className="banner banner-error" role="alert" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <div className="banner-title">{t("commonError")}</div>
              <p>{error}</p>
            </div>
          </div>
        ) : null}
      </section>

      <section className="card" aria-live="polite">
        <h2 className="card-title">{t("projectResultTitle")}</h2>
        {!result ? (
          <div style={{ marginTop: 12 }}>
            <EmptyState title={t("projectNoResult")} hint={t("projectNoResultHint")} />
          </div>
        ) : (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>
                {t("projectSucceeded")} / {t("projectFailed")} / {t("projectTotal")}
              </dt>
              <dd dir="ltr">
                {result.succeeded} / {result.failed} / {result.total}
              </dd>
              <dt>{t("projectElapsed")}</dt>
              <dd dir="ltr">{result.elapsed_ms}</dd>
              <dt>{t("projectCacheStats")}</dt>
              <dd dir="ltr">
                {result.cache_enabled
                  ? `${result.cache_hits ?? "—"} / ${result.cache_misses ?? "—"}`
                  : "off"}
              </dd>
              <dt>{t("projectOutputDir")}</dt>
              <dd className="path" dir="ltr">
                {result.output_dir}
              </dd>
            </dl>
            <h3 className="section-title" style={{ marginTop: 16 }}>
              {t("projectOutputs")}{" "}
              <span dir="ltr">({result.outputs.length})</span>
            </h3>
            <ul className="outline-list" dir="ltr">
              {result.outputs.map((output) => (
                <li key={output} className="path">
                  {output}
                </li>
              ))}
            </ul>
            {result.outputs_truncated ? (
              <p className="card-sub">{t("projectMoreOutputs")}</p>
            ) : null}
          </>
        )}
        {job?.log ? (
          <div style={{ marginTop: 12 }}>
            <Disclosure title={t("projectLog")}>
              <pre className="mono-block" dir="ltr">
                {job.log}
              </pre>
            </Disclosure>
          </div>
        ) : null}
      </section>
    </div>
  );
}
