import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { LayoutDashboard, Mic, Settings as SettingsIcon } from "lucide-react";
import ConfirmDialog from "./components/ConfirmDialog";
import Assistant from "./pages/Assistant";
import Dashboard from "./pages/Dashboard";
import SettingsPage from "./pages/Settings";
import { backend, ListeningStatus } from "./services/backend";

const tabs = [
  { id: "assistant", label: "Assistant", icon: Mic },
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "settings", label: "Settings", icon: SettingsIcon },
] as const;

export default function App() {
  const [tab, setTab] = useState<(typeof tabs)[number]["id"]>("assistant");
  const [status, setStatus] = useState<ListeningStatus>({ listening: false, message: "", transcript: null, confirm: null });
  const [level, setLevel] = useState(0);

  // Rust reports every change, including ones started by the shortcut.
  useEffect(() => {
    const stops = [
      listen("vox://activated", () => setTab("assistant")),
      listen<ListeningStatus>("vox://listening", (e) => {
        setStatus(e.payload);
        setLevel(0);
        if (e.payload.listening) setTab("assistant");
      }),
      listen<number>("vox://level", (e) => setLevel(e.payload)),
    ];
    // Covers recording that began before the window finished loading.
    backend.listeningStatus().then(setStatus).catch(console.error);
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center justify-between border-b border-white/10 px-5 py-3">
        <span className="text-sm font-semibold tracking-[0.35em]">ULTRON</span>
        <nav className="flex gap-1">
          {tabs.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              title={label}
              aria-label={label}
              onClick={() => setTab(id)}
              className={`rounded-lg p-2 ${tab === id ? "bg-white/10" : "text-white/50 hover:text-white"}`}
            >
              <Icon size={18} />
            </button>
          ))}
        </nav>
      </header>
      <main className="flex-1 overflow-y-auto p-5">
        {tab === "assistant" && <Assistant status={status} level={level} />}
        {tab === "dashboard" && <Dashboard status={status} />}
        {tab === "settings" && <SettingsPage />}
      </main>
      {status.confirm && (
        <ConfirmDialog
          prompt={status.confirm}
          onConfirm={() => void backend.confirmAction(status.confirm!.id).catch(console.error)}
          onCancel={() => void backend.cancelAction(status.confirm!.id).catch(console.error)}
        />
      )}
    </div>
  );
}
