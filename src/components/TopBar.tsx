import type { ReactNode } from "react";
import { useApp, type PageId } from "../app-context";
import { useI18n } from "../i18n";
import { Button } from "./Button";
import { IconCommand } from "./icons";

const PAGE_LABEL_KEYS: Record<PageId, string> = {
  home: "navHome",
  convert: "navConvert",
  reader: "navReader",
  compare: "navCompare",
  chunk: "navChunk",
  extract: "navExtract",
  "mail-merge": "navMailMerge",
  project: "navProject",
  live: "navLive",
  inspect: "navInspect",
  history: "navHistory",
  editor: "navEditor",
  library: "navLibrary",
  templates: "navTemplates",
  workflows: "navWorkflows",
  ocr: "navOcr",
  search: "navSearch",
  ai: "navAi",
  publish: "navPublish",
  settings: "navSettings",
};

export function TopBar({
  actions,
  onOpenPalette,
}: {
  actions?: ReactNode;
  onOpenPalette: () => void;
}) {
  const { page, navigate } = useApp();
  const { t } = useI18n();

  return (
    <header className="top-bar">
      <nav className="breadcrumbs" aria-label="Breadcrumb">
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => navigate("home")}>
          {t("appName")}
        </button>
        {page !== "home" ? (
          <>
            <span className="breadcrumb-sep" aria-hidden>
              /
            </span>
            <span className="breadcrumb-current">
              {t(PAGE_LABEL_KEYS[page] as never)}
            </span>
          </>
        ) : null}
      </nav>
      <div className="top-bar-actions">
        {actions}
        <Button variant="ghost" size="sm" onClick={onOpenPalette} title="Ctrl+K">
          <IconCommand size={15} />
          Ctrl+K
        </Button>
      </div>
    </header>
  );
}
