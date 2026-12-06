import { useEffect, useState } from "react";
import { AppProvider, useApp } from "./app-context";
import { I18nProvider } from "./i18n";
import { NavRail } from "./components/NavRail";
import { TopBar } from "./components/TopBar";
import { StatusBar } from "./components/StatusBar";
import { CommandPalette } from "./components/CommandPalette";
import { ToastHost } from "./components/Toast";
import { Home } from "./pages/Home";
import { Convert } from "./pages/Convert";
import { Reader } from "./pages/Reader";
import { Compare } from "./pages/Compare";
import { Chunk } from "./pages/Chunk";
import { Inspect } from "./pages/Inspect";
import { History } from "./pages/History";
import { Editor } from "./pages/Editor";
import { Library } from "./pages/Library";
import { Templates } from "./pages/Templates";
import { Workflows } from "./pages/Workflows";
import { Ocr } from "./pages/Ocr";
import { Search } from "./pages/Search";
import { Ai } from "./pages/Ai";
import { Publish } from "./pages/Publish";
import { Settings } from "./pages/Settings";
import type { Language } from "./api";
import "./styles/tokens.css";
import "./components/components.css";
import "./styles/layout.css";

function Shell() {
  const { page, statusInfo } = useApp();
  const [paletteOpen, setPaletteOpen] = useState(false);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app-shell">
      <NavRail />
      <div className="app-main">
        <TopBar onOpenPalette={() => setPaletteOpen(true)} />
        <main className="page-scroll">
          {page === "home" ? <Home /> : null}
          {page === "convert" ? <Convert /> : null}
          {page === "reader" ? <Reader /> : null}
          {page === "compare" ? <Compare /> : null}
          {page === "chunk" ? <Chunk /> : null}
          {page === "inspect" ? <Inspect /> : null}
          {page === "history" ? <History /> : null}
          {page === "editor" ? <Editor /> : null}
          {page === "library" ? <Library /> : null}
          {page === "templates" ? <Templates /> : null}
          {page === "workflows" ? <Workflows /> : null}
          {page === "ocr" ? <Ocr /> : null}
          {page === "search" ? <Search /> : null}
          {page === "ai" ? <Ai /> : null}
          {page === "publish" ? <Publish /> : null}
          {page === "settings" ? <Settings /> : null}
        </main>
        <StatusBar format={statusInfo.format} wordCount={statusInfo.wordCount} />
      </div>
      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
      <ToastHost />
    </div>
  );
}

export default function App() {
  const [language, setLanguage] = useState<Language>("en");
  return (
    <I18nProvider language={language} onLanguageChange={setLanguage}>
      <AppProvider>
        <Shell />
      </AppProvider>
    </I18nProvider>
  );
}
