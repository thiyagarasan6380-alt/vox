import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { useCallback, useEffect, useState } from "react";
import ConfirmDialog from "./components/ConfirmDialog";
import ControlBar from "./components/hud/ControlBar";
import Drawer from "./components/hud/Drawer";
import Header from "./components/hud/Header";
import NeuralCore from "./components/hud/NeuralCore";
import StatusPanel from "./components/hud/StatusPanel";
import SystemPanel from "./components/hud/SystemPanel";
import Transcript from "./components/hud/Transcript";
import { useAssistant } from "./hooks/useAssistant";
import Memory from "./pages/Memory";
import SettingsPage from "./pages/Settings";
import { backend, Settings } from "./services/backend";

export default function App() {
  const { status, level, state, log, millis, loadHistory, handsFree } = useAssistant();
  const [settings, setSettings] = useState<Settings>();
  const [drawer, setDrawer] = useState<"memory" | "settings">();
  const [error, setError] = useState("");

  const loadSettings = useCallback(() => {
    backend.getSettings().then(setSettings).catch((e) => setError(String(e)));
  }, []);
  useEffect(loadSettings, [loadSettings]);
  useEffect(() => {
    // The shortcut brings the main view forward.
    const stop = listen("vox://activated", () => setDrawer(undefined));
    return () => void stop.then((s) => s());
  }, []);

  const change = (patch: Partial<Settings>) => {
    if (!settings) return;
    backend
      .saveSettings({ ...settings, ...patch })
      .then(() => {
        setError("");
        loadSettings();
      })
      .catch((e) => setError(String(e)));
  };

  const close = useCallback(() => {
    setDrawer(undefined);
    loadSettings();
    loadHistory();
  }, [loadSettings, loadHistory]);

  return (
    <div className="hud-grid flex h-screen flex-col">
      <Header cloud={!!settings && settings.aiMode !== "local"} onMemory={() => setDrawer("memory")} onSettings={() => setDrawer("settings")} />
      {error && (
        <button className="border-b border-neo bg-neo/15 px-4 py-1 text-left" onClick={() => setError("")}>
          {error} (dismiss)
        </button>
      )}
      <main className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-3 lg:grid lg:grid-cols-[290px_1fr_290px] lg:overflow-hidden">
        <div className="order-2 flex min-h-0 shrink-0 flex-col lg:order-1">
          <Transcript log={log} />
        </div>
        <div className="relative order-1 min-h-80 shrink-0 lg:order-2 lg:min-h-0">
          <NeuralCore state={state} level={level} />
          <motion.p key={state} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} className="label absolute inset-x-0 bottom-1 text-center">
            {state}
          </motion.p>
        </div>
        <div className="order-3 flex min-h-0 shrink-0 flex-col gap-3 lg:overflow-y-auto">
          <SystemPanel settings={settings} millis={millis} onMode={(aiMode) => change({ aiMode })} />
          <StatusPanel state={state} status={status} log={log} />
        </div>
      </main>
      <ControlBar
        listening={status.listening}
        handsFree={handsFree}
        busy={state === "thinking"}
        seer={!settings || settings.aiMode === "local" ? "" : settings.onlineProvider === "openai" ? "OpenAI" : "Google Gemini"}
        pilot={settings?.automationEnabled ?? true}
        onPilot={() => change({ automationEnabled: !settings?.automationEnabled })}
        onError={setError}
      />
      <AnimatePresence>
        {drawer === "memory" && (
          <Drawer title="Memory and history" onClose={close}>
            <Memory />
          </Drawer>
        )}
        {drawer === "settings" && (
          <Drawer title="Settings" onClose={close}>
            <SettingsPage />
          </Drawer>
        )}
      </AnimatePresence>
      {status.confirm && (
        <ConfirmDialog
          prompt={status.confirm}
          onConfirm={() => void backend.confirmAction(status.confirm!.id).catch((e) => setError(String(e)))}
          onCancel={() => void backend.cancelAction(status.confirm!.id).catch(console.error)}
        />
      )}
    </div>
  );
}
