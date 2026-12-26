import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { LayoutDashboard, Mic, Settings as SettingsIcon } from "lucide-react";
import Assistant from "./pages/Assistant";
import Dashboard from "./pages/Dashboard";
import SettingsPage from "./pages/Settings";

const tabs = [
  { id: "assistant", label: "Assistant", icon: Mic },
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "settings", label: "Settings", icon: SettingsIcon },
] as const;

export default function App() {
  const [tab, setTab] = useState<(typeof tabs)[number]["id"]>("assistant");
  const [activations, setActivations] = useState(0);

  // Rust emits this event when the shortcut, tray or `vox --activate` shows the window.
  useEffect(() => {
    const unlisten = listen("vox://activated", () => {
      setActivations((n) => n + 1);
      setTab("assistant");
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  return (
    <div className="flex h-screen flex-col">
      <header className="flex items-center justify-between border-b border-white/10 px-5 py-3">
        <span className="text-sm font-semibold tracking-[0.35em]">VOX</span>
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
        {tab === "assistant" && <Assistant activations={activations} />}
        {tab === "dashboard" && <Dashboard />}
        {tab === "settings" && <SettingsPage />}
      </main>
    </div>
  );
}
