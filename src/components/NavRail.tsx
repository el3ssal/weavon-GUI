import { useApp, type PageId } from "../app-context";
import { useI18n } from "../i18n";
import {
  IconAi,
  IconChunk,
  IconCompare,
  IconConvert,
  IconEditor,
  IconExtract,
  IconHistory,
  IconHome,
  IconInspect,
  IconLibrary,
  IconLive,
  IconMailMerge,
  IconProject,
  IconOcr,
  IconPublish,
  IconReader,
  LogoMark,
  IconSearch,
  IconSettings,
  IconTemplate,
  IconWorkflow,
  type IconProps,
} from "./icons";
import type { ComponentType } from "react";

const NAV_ITEMS: { id: PageId; icon: ComponentType<IconProps>; labelKey: string }[] = [
  { id: "home", icon: IconHome, labelKey: "navHome" },
  { id: "convert", icon: IconConvert, labelKey: "navConvert" },
  { id: "reader", icon: IconReader, labelKey: "navReader" },
  { id: "compare", icon: IconCompare, labelKey: "navCompare" },
  { id: "chunk", icon: IconChunk, labelKey: "navChunk" },
  { id: "extract", icon: IconExtract, labelKey: "navExtract" },
  { id: "mail-merge", icon: IconMailMerge, labelKey: "navMailMerge" },
  { id: "project", icon: IconProject, labelKey: "navProject" },
  { id: "live", icon: IconLive, labelKey: "navLive" },
  { id: "inspect", icon: IconInspect, labelKey: "navInspect" },
  { id: "editor", icon: IconEditor, labelKey: "navEditor" },
  { id: "library", icon: IconLibrary, labelKey: "navLibrary" },
  { id: "templates", icon: IconTemplate, labelKey: "navTemplates" },
  { id: "workflows", icon: IconWorkflow, labelKey: "navWorkflows" },
  { id: "ocr", icon: IconOcr, labelKey: "navOcr" },
  { id: "search", icon: IconSearch, labelKey: "navSearch" },
  { id: "ai", icon: IconAi, labelKey: "navAi" },
  { id: "publish", icon: IconPublish, labelKey: "navPublish" },
  { id: "history", icon: IconHistory, labelKey: "navHistory" },
  { id: "settings", icon: IconSettings, labelKey: "navSettings" },
];

export function NavRail() {
  const { page, navigate, engine, engineError } = useApp();
  const { t } = useI18n();

  const health = engineError
    ? { cls: "health-dot-unknown", label: t("statusBarEngineMissing") }
    : engine
      ? engine.available
        ? { cls: "health-dot-ok", label: `${t("statusAvailable")}${engine.version ? ` · ${engine.version}` : ""}` }
        : { cls: "health-dot-bad", label: t("statusUnavailable") }
      : { cls: "health-dot-unknown", label: t("commonLoading") };

  return (
    <nav className="nav-rail" aria-label="Primary">
      <div className="nav-brand">
        <span className="nav-brand-mark" aria-hidden>
          <LogoMark size={30} />
        </span>
        <span className="nav-brand-name">{t("appName")}</span>
      </div>
      {NAV_ITEMS.map((item) => {
        const Icon = item.icon;
        return (
          <button
            key={item.id}
            type="button"
            className={`nav-item ${page === item.id ? "nav-item-active" : ""}`}
            aria-current={page === item.id ? "page" : undefined}
            onClick={() => navigate(item.id)}
          >
            <Icon />
            {t(item.labelKey as never)}
          </button>
        );
      })}
      <div className="nav-spacer" />
      <button type="button" className="nav-health" onClick={() => navigate("settings")}>
        <span className={`health-dot ${health.cls}`} aria-hidden />
        <span>{health.label}</span>
      </button>
    </nav>
  );
}
