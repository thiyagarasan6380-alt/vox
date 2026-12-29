import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import ConfirmDialog from "../components/ConfirmDialog";
import { AppInfo, backend, HistoryEntry, ListeningStatus, Microphone, Note, Prompt, Settings, ShortcutStatus, SystemStats } from "../services/backend";

/** The database stores UTC; show the user's own time. */
const localTime = (utc: string) =>
  new Date(`${utc.replace(" ", "T")}Z`).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

const gib = (bytes: number) => (bytes / 1024 ** 3).toFixed(1);

function SystemLoad() {
  const [stats, setStats] = useState<SystemStats>();

  useEffect(() => {
    const read = () => void backend.systemStats().then(setStats).catch(console.error);
    read();
    const timer = setInterval(read, 3000);
    return () => clearInterval(timer);
  }, []);

  if (!stats) return null;
  const rows: [string, string, number][] = [
    ["Processor", `${Math.round(stats.cpuPercent)}%`, stats.cpuPercent / 100],
    ["Memory", `${gib(stats.memoryUsed)} of ${gib(stats.memoryTotal)} GB`, stats.memoryUsed / stats.memoryTotal],
  ];
  if (stats.diskTotal > 0) {
    const used = stats.diskTotal - stats.diskFree;
    rows.push(["Storage", `${gib(stats.diskFree)} GB free of ${gib(stats.diskTotal)}`, used / stats.diskTotal]);
  }

  return (
    <section className="card space-y-3">
      {rows.map(([label, text, share]) => (
        <div key={label}>
          <div className="flex justify-between">
            <span className="text-white/40">{label}</span>
            <span>{text}</span>
          </div>
          <div className="mt-1 h-1.5 overflow-hidden rounded bg-white/10">
            <div className="h-full bg-white/60" style={{ width: `${Math.min(100, share * 100)}%` }} />
          </div>
        </div>
      ))}
    </section>
  );
}

function Notes() {
  const [notes, setNotes] = useState<Note[]>([]);
  const load = () => void backend.listNotes().then(setNotes).catch(console.error);

  useEffect(() => {
    load();
    const stop = listen("vox://listening", load);
    return () => void stop.then((s) => s());
  }, []);

  return (
    <section className="card space-y-3">
      <h2 className="font-semibold">What Ultron remembers</h2>
      {notes.length === 0 && <p className="text-white/50">Say "remember that …" to add a note.</p>}
      <ul className="space-y-2">
        {notes.map((note) => (
          <li key={note.id} className="flex items-start justify-between gap-3 border-t border-white/10 pt-2">
            <span className="select-text break-words">{note.text}</span>
            <button className="text-xs text-red-300" onClick={() => void backend.deleteNote(note.id).then(load).catch(console.error)}>
              Delete
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export default function Dashboard({ status }: { status: ListeningStatus }) {
  const [data, setData] = useState<[AppInfo, Settings, ShortcutStatus, Microphone[]]>();
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [prompt, setPrompt] = useState<Prompt>();
  const [error, setError] = useState("");

  const loadHistory = () => backend.listHistory().then(setHistory).catch((e) => setError(String(e)));

  useEffect(() => {
    // A missing sound system must not hide the rest of the page.
    const microphones = backend.listMicrophones().catch(() => [] as Microphone[]);
    Promise.all([backend.appInfo(), backend.getSettings(), backend.shortcutStatus(), microphones])
      .then(setData)
      .catch((e) => setError(String(e)));
  }, []);

  // Reload whenever a command finishes.
  useEffect(() => {
    loadHistory();
    const stop = listen("vox://listening", () => void loadHistory());
    return () => void stop.then((s) => s());
  }, []);

  if (error) return <p className="text-sm text-red-300">{error}</p>;
  if (!data) return null;
  const [info, settings, shortcut, microphones] = data;

  const online = settings.onlineProvider === "gemini" ? settings.geminiModel : settings.openaiModel;
  const models = {
    local: settings.ollamaModel,
    online,
    hybrid: `${settings.ollamaModel}, then ${online}`,
  };
  const provider = settings.onlineProvider === "gemini" ? "Gemini" : "OpenAI";
  const providers = { local: "Local (Ollama)", online: provider, hybrid: `Hybrid: Ollama, then ${provider}` };
  const microphone = settings.microphone
    ? (microphones.find((m) => m.id === settings.microphone)?.name ?? "Chosen microphone is not connected")
    : microphones.length
      ? "System default"
      : "No microphone found";

  const rows = [
    ["Status", status.listening ? "Listening" : "Ready"],
    ["AI", providers[settings.aiMode]],
    ["Model", models[settings.aiMode]],
    ["Speech model", `Whisper ${settings.whisperModel}`],
    ["Microphone", microphone],
    ["Spoken replies", settings.voiceReplies ? "On" : "Off"],
    ["Shortcut", `${settings.shortcut}: ${shortcut.message}`],
    ["Version", `${info.version} on ${info.os} (${info.session})`],
  ];

  return (
    <div className="space-y-4 text-sm">
      <SystemLoad />

      <dl className="card space-y-3">
        {rows.map(([label, value]) => (
          <div key={label}>
            <dt className="text-white/40">{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>

      <Notes />

      <section className="card space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="font-semibold">Recent commands</h2>
          {history.length > 0 && (
            <button className="btn text-red-300" onClick={() => backend.requestClearHistory().then(setPrompt).catch((e) => setError(String(e)))}>
              Delete history
            </button>
          )}
        </div>
        {!settings.saveHistory && <p className="text-white/50">History is off. New commands are not saved.</p>}
        {history.length === 0 && <p className="text-white/50">Nothing yet.</p>}
        <ul className="space-y-3">
          {history.map((entry) => (
            <li key={entry.id} className="border-t border-white/10 pt-3">
              <p>{entry.heard}</p>
              <p className="text-white/60">{entry.result}</p>
              <p className="text-xs text-white/40">
                {localTime(entry.createdAt)} · {entry.source}
              </p>
            </li>
          ))}
        </ul>
      </section>

      {prompt && (
        <ConfirmDialog
          prompt={prompt}
          onCancel={() => {
            backend.cancelAction(prompt.id).catch(console.error);
            setPrompt(undefined);
          }}
          onConfirm={() => {
            setPrompt(undefined);
            backend.confirmAction(prompt.id).then(loadHistory).catch((e) => setError(String(e)));
          }}
        />
      )}
    </div>
  );
}
