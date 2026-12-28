import { useEffect, useState } from "react";
import { AppInfo, backend, Settings, ShortcutStatus } from "../services/backend";

export default function Dashboard() {
  const [data, setData] = useState<[AppInfo, Settings, ShortcutStatus]>();
  const [error, setError] = useState("");

  useEffect(() => {
    Promise.all([backend.appInfo(), backend.getSettings(), backend.shortcutStatus()])
      .then(setData)
      .catch((e) => setError(String(e)));
  }, []);

  if (error) return <p className="text-sm text-red-300">{error}</p>;
  if (!data) return null;
  const [info, settings, shortcut] = data;

  const rows = [
    ["Version", info.version],
    ["System", `${info.os} (${info.session})`],
    ["Shortcut", `${settings.shortcut}: ${shortcut.message}`],
    ["AI mode", settings.aiMode === "local" ? "local (Ollama)" : `${settings.aiMode} (${settings.onlineProvider})`],
    ["Local model", settings.ollamaModel],
    ["Microphone", settings.microphone ? "Chosen in Settings" : "System default"],
    ["Recent conversations", "None"],
  ];

  return (
    <dl className="card space-y-3 text-sm">
      {rows.map(([label, value]) => (
        <div key={label}>
          <dt className="text-white/40">{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}
