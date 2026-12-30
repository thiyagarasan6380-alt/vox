import { motion } from "framer-motion";
import { useEffect, useState } from "react";
import { AiMode, backend, Settings, SystemStats } from "../../services/backend";

const gib = (bytes: number) => (bytes / 1024 ** 3).toFixed(1);
const uptime = (s: number) => `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;

function Meter({ label, text, share }: { label: string; text: string; share: number }) {
  return (
    <div>
      <p className="flex justify-between"><span className="text-white/45">{label}</span><span>{text}</span></p>
      <div className="mt-1 h-1 bg-neo/10">
        <motion.div className="h-full bg-neo shadow-[0_0_8px_#ff4b35]" animate={{ width: `${Math.min(100, share * 100)}%` }} />
      </div>
    </div>
  );
}

const Row = ({ label, value }: { label: string; value: string }) => (
  <p className="flex justify-between gap-3"><span className="text-white/45">{label}</span><span className="truncate" title={value}>{value}</span></p>
);

export default function SystemPanel({ settings, millis, onMode }: { settings?: Settings; millis?: number; onMode: (mode: AiMode) => void }) {
  const [stats, setStats] = useState<SystemStats>();
  const [more, setMore] = useState(false);

  useEffect(() => {
    const read = () => {
      if (!document.hidden) backend.systemStats().then(setStats).catch(console.error);
    };
    read();
    const timer = setInterval(read, 3000);
    return () => clearInterval(timer);
  }, []);

  const online = settings?.onlineProvider === "openai" ? settings.openaiModel : settings?.geminiModel;
  const model = !settings ? "—" : settings.aiMode === "local" ? settings.ollamaModel : (online ?? "—");

  return (
    <section className="panel space-y-3" aria-label="System monitor">
      <h2 className="label">System monitor</h2>
      <Meter label="CPU" text={stats ? `${Math.round(stats.cpuPercent)}%` : "—"} share={(stats?.cpuPercent ?? 0) / 100} />
      <Meter label="RAM" text={stats ? `${gib(stats.memoryUsed)} / ${gib(stats.memoryTotal)} GB` : "—"} share={stats ? stats.memoryUsed / stats.memoryTotal : 0} />
      <label className="flex items-center justify-between gap-2">
        <span className="text-white/45">AI mode</span>
        <select className="border border-neo/30 bg-black px-2 py-0.5" value={settings?.aiMode ?? "local"} onChange={(e) => onMode(e.target.value as AiMode)}>
          <option value="local">Local</option>
          <option value="hybrid">Hybrid</option>
          <option value="online">Online</option>
        </select>
      </label>
      <Row label="Model" value={model} />
      <Row label="Last response" value={millis === undefined ? "—" : `${(millis / 1000).toFixed(1)} s`} />
      <Row label="Voice engine" value={settings ? `Whisper ${settings.whisperModel}${settings.voiceReplies ? " + Piper" : ""}` : "—"} />
      <Row label="Uptime" value={stats ? uptime(stats.uptime) : "—"} />
      <button className="label" aria-expanded={more} onClick={() => setMore(!more)}>{more ? "− Less" : "+ Detailed readings"}</button>
      {more && stats && (
        <div className="space-y-2">
          {stats.diskTotal > 0 && <Meter label="Storage used" text={`${gib(stats.diskFree)} GB free`} share={(stats.diskTotal - stats.diskFree) / stats.diskTotal} />}
          <Row label="Shortcut" value={settings?.shortcut ?? "—"} />
          <Row label="Spoken replies" value={settings?.voiceReplies ? "On" : "Off"} />
          <Row label="History" value={settings?.saveHistory ? "Kept here" : "Off"} />
        </div>
      )}
    </section>
  );
}
