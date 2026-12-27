import { useEffect, useState } from "react";
import { backend, Microphone, Provider, Settings, ShortcutStatus } from "../services/backend";

export default function SettingsPage() {
  const [form, setForm] = useState<Settings>();
  const [shortcut, setShortcut] = useState<ShortcutStatus>();
  const [note, setNote] = useState("");
  const [microphones, setMicrophones] = useState<Microphone[]>([]);

  const load = () =>
    Promise.all([backend.getSettings(), backend.shortcutStatus()]).then(([s, st]) => {
      setForm(s);
      setShortcut(st);
    });

  useEffect(() => {
    load().catch((e) => setNote(String(e)));
    backend.listMicrophones().then(setMicrophones).catch((e) => setNote(String(e)));
  }, []);

  /** Runs a backend action and shows its result or its readable error. */
  const run = async (action: () => Promise<unknown>, done: string) => {
    try {
      await action();
      setNote(done);
    } catch (e) {
      setNote(String(e));
    }
  };

  if (!form) return <p className="text-sm">{note}</p>;
  const set = (patch: Partial<Settings>) => setForm({ ...form, ...patch });

  return (
    <div className="space-y-4 text-sm">
      {note && <p role="status" className="card sticky top-0 z-10 !bg-[#17181c]">{note}</p>}

      <section className="card space-y-3">
        <label className="block">
          Shortcut
          <input className="field" value={form.shortcut} onChange={(e) => set({ shortcut: e.target.value })} />
        </label>
        {shortcut && <p className="text-white/50">{shortcut.message}</p>}
        {shortcut?.method === "gnome" && (
          <button className="btn" onClick={() => run(async () => setShortcut(await backend.setupGnomeShortcut()), "Ubuntu shortcut saved.")}>
            Set up Ubuntu shortcut
          </button>
        )}
        {shortcut && shortcut.method !== "builtin" && (
          <code className="block select-text break-all text-white/60">{shortcut.command}</code>
        )}
        <label className="block">
          Microphone
          <select className="field" value={form.microphone ?? ""} onChange={(e) => set({ microphone: e.target.value || null })}>
            <option value="">System default</option>
            {form.microphone && !microphones.some((m) => m.id === form.microphone) && (
              <option value={form.microphone}>Chosen microphone (not connected)</option>
            )}
            {microphones.map((m) => (
              <option key={m.id} value={m.id}>{m.name}</option>
            ))}
          </select>
        </label>
        <label className="block">
          AI mode
          <select className="field" value={form.aiMode} onChange={(e) => set({ aiMode: e.target.value as Settings["aiMode"] })}>
            <option value="local">Local</option>
            <option value="online">Online</option>
            <option value="hybrid">Hybrid</option>
          </select>
        </label>
        <label className="block">
          Ollama address
          <input className="field" value={form.ollamaUrl} onChange={(e) => set({ ollamaUrl: e.target.value })} />
        </label>
        <label className="block">
          Local model
          <input className="field" value={form.ollamaModel} onChange={(e) => set({ ollamaModel: e.target.value })} />
        </label>
        <label className="block">
          Speech model
          <select className="field" value={form.whisperModel} onChange={(e) => set({ whisperModel: e.target.value as Settings["whisperModel"] })}>
            <option value="tiny">tiny (faster)</option>
            <option value="base">base (more accurate)</option>
          </select>
        </label>
        <button className="btn" onClick={() => run(async () => setShortcut(await backend.saveSettings(form)), "Settings saved.")}>
          Save settings
        </button>
      </section>

      <section className="card space-y-3">
        <p className="text-white/50">API keys are stored in your system's credential store.</p>
        <ApiKey provider="gemini" label="Gemini" run={run} />
        <ApiKey provider="openai" label="OpenAI" run={run} />
      </section>

      <button
        className="btn text-red-300"
        onClick={() => {
          if (confirm("Delete all VOX settings, history and API keys?"))
            run(async () => {
              await backend.clearData();
              await load();
            }, "All data cleared.");
        }}
      >
        Clear all data
      </button>
    </div>
  );
}

function ApiKey({ provider, label, run }: { provider: Provider; label: string; run: (a: () => Promise<unknown>, done: string) => void }) {
  const [key, setKey] = useState("");
  const [saved, setSaved] = useState<boolean>();
  const refresh = () => backend.hasApiKey(provider).then(setSaved);

  useEffect(() => {
    refresh().catch(() => setSaved(undefined));
  }, []);

  return (
    <div>
      <label className="block">
        {label} key {saved ? "(saved)" : ""}
        <input type="password" className="field" value={key} onChange={(e) => setKey(e.target.value)} />
      </label>
      <div className="mt-2 flex gap-2">
        <button className="btn" onClick={() => run(async () => { await backend.setApiKey(provider, key); setKey(""); await refresh(); }, `${label} key saved.`)}>
          Save key
        </button>
        <button className="btn" onClick={() => run(async () => { await backend.deleteApiKey(provider); await refresh(); }, `${label} key removed.`)}>
          Remove
        </button>
      </div>
    </div>
  );
}
