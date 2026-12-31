import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import ConfirmDialog from "../components/ConfirmDialog";
import { backend, Microphone, ModelStatus, Prompt, Provider, Settings, ShortcutStatus, SpeechModel } from "../services/backend";

export default function SettingsPage() {
  const [form, setForm] = useState<Settings>();
  const [shortcut, setShortcut] = useState<ShortcutStatus>();
  const [note, setNote] = useState("");
  const [prompt, setPrompt] = useState<Prompt>();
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
        {form.aiMode !== "online" && (
          <>
            <label className="block">
              Ollama address
              <input className="field" value={form.ollamaUrl} onChange={(e) => set({ ollamaUrl: e.target.value })} />
            </label>
            <label className="block">
              Local model
              <input className="field" value={form.ollamaModel} onChange={(e) => set({ ollamaModel: e.target.value })} />
            </label>
            <AiCheck label="Test local AI" check={backend.localAiStatus} />
          </>
        )}
        {form.aiMode !== "local" && (
          <>
            <p className="text-white/60">
              {form.aiMode === "online"
                ? "Commands that Neo does not know by itself are sent as text to the provider below."
                : "Commands that the local AI cannot work out are sent as text to the provider below."}
              {" "}Your audio and files are not sent.
            </p>
            <label className="block">
              Online provider
              <select className="field" value={form.onlineProvider} onChange={(e) => set({ onlineProvider: e.target.value as Settings["onlineProvider"] })}>
                <option value="gemini">Gemini</option>
                <option value="openai">OpenAI</option>
              </select>
            </label>
            <label className="block">
              Online model
              {form.onlineProvider === "gemini" ? (
                <input className="field" value={form.geminiModel} onChange={(e) => set({ geminiModel: e.target.value })} />
              ) : (
                <input className="field" value={form.openaiModel} onChange={(e) => set({ openaiModel: e.target.value })} />
              )}
            </label>
            <AiCheck label="Test online AI" check={backend.onlineAiStatus} />
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={form.shareNotesOnline} onChange={(e) => set({ shareNotesOnline: e.target.checked })} />
              Send my remembered notes with online conversation
            </label>
          </>
        )}
        {form.aiMode !== "local" && (
          <label className="flex items-start gap-2">
            <input type="checkbox" className="mt-1" checked={form.cloudSpeech} onChange={(e) => set({ cloudSpeech: e.target.checked })} />
            <span>
              Hear me with Gemini (more accurate). Each command's voice recording is sent to Google. On the free
              plan Google may use it and people may review it.
            </span>
          </label>
        )}
        <label className="block">
          Speech model
          <select className="field" value={form.whisperModel} onChange={(e) => set({ whisperModel: e.target.value as Settings["whisperModel"] })}>
            <option value="tiny">tiny (faster)</option>
            <option value="base">base (balanced)</option>
            <option value="small">small (most accurate, slower)</option>
          </select>
        </label>
        <label className="block">
          Spoken language
          <select className="field" value={form.language} onChange={(e) => set({ language: e.target.value as Settings["language"] })}>
            <option value="en">English</option>
            <option value="auto">Detect automatically</option>
            <option value="ta">Tamil</option>
            <option value="hi">Hindi</option>
            <option value="te">Telugu</option>
            <option value="ml">Malayalam</option>
            <option value="kn">Kannada</option>
          </select>
        </label>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={form.voiceReplies} onChange={(e) => set({ voiceReplies: e.target.checked })} />
          Speak replies
        </label>
        <AiCheck label="Test voice" check={backend.testVoice} />
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={form.saveHistory} onChange={(e) => set({ saveHistory: e.target.checked })} />
          Keep command history on this computer
        </label>
        <label className="flex items-center gap-2">
          <input type="checkbox" checked={form.startAtLogin} onChange={(e) => set({ startAtLogin: e.target.checked })} />
          Start Neo when I log in
        </label>
        <label className="block">
          Folders Neo may use (one per line)
          <textarea
            className="field"
            rows={3}
            value={form.approvedFolders.join("\n")}
            onChange={(e) => set({ approvedFolders: e.target.value.split("\n") })}
          />
        </label>
        <ModelDownload key={form.whisperModel} model={form.whisperModel} run={run} />
        <button className="btn" onClick={() => run(async () => setShortcut(await backend.saveSettings({ ...form, approvedFolders: form.approvedFolders.map((f) => f.trim()).filter(Boolean) })), "Settings saved.")}>
          Save settings
        </button>
      </section>

      <section className="card space-y-3">
        <p className="text-white/50">API keys are stored in your system's credential store.</p>
        <ApiKey provider="gemini" label="Gemini" run={run} />
        <ApiKey provider="openai" label="OpenAI" run={run} />
        <ApiKey provider="tavily" label="Tavily (web search)" run={run} />
        <p className="text-white/50">
          "Look up …" sends your search words to Tavily, or to Wikipedia without a key, in any AI mode.
        </p>
      </section>

      <button
        className="btn text-red-300"
        onClick={() => backend.requestClearData().then(setPrompt).catch((e) => setNote(String(e)))}
      >
        Clear all data
      </button>

      {prompt && (
        <ConfirmDialog
          prompt={prompt}
          onCancel={() => {
            backend.cancelAction(prompt.id).catch(console.error);
            setPrompt(undefined);
          }}
          onConfirm={() => {
            setPrompt(undefined);
            run(async () => {
              await backend.confirmAction(prompt.id);
              await load();
            }, "All data cleared.");
          }}
        />
      )}
    </div>
  );
}

/** Tests what is saved, so save changes first. */
function AiCheck({ label, check }: { label: string; check: () => Promise<string> }) {
  const [result, setResult] = useState("");

  return (
    <div className="space-y-1">
      <button
        type="button"
        className="btn"
        onClick={() => {
          setResult("Checking…");
          check().then(setResult).catch((e) => setResult(String(e)));
        }}
      >
        {label}
      </button>
      {result && <p className="text-white/60">{result}</p>}
    </div>
  );
}

function ModelDownload({ model, run }: { model: SpeechModel; run: (a: () => Promise<unknown>, done: string) => void }) {
  const [status, setStatus] = useState<ModelStatus>();
  const [percent, setPercent] = useState(0);
  const refresh = () => backend.speechModelStatus(model).then(setStatus);

  useEffect(() => {
    refresh().catch(console.error);
    const stop = listen<number>("vox://download", (e) => {
      setPercent(e.payload);
      if (e.payload === 100) setTimeout(() => refresh().catch(console.error), 1500);
    });
    return () => void stop.then((s) => s());
  }, []);

  if (!status) return null;
  const size = { tiny: "75 MB", base: "142 MB", small: "466 MB" }[model];

  if (status.downloading) return <p role="status">Downloading… {percent}%</p>;
  return status.installed ? (
    <div className="flex items-center gap-2">
      <span className="text-white/60">Model downloaded.</span>
      <button type="button" className="btn" onClick={() => run(async () => { await backend.deleteSpeechModel(model); await refresh(); }, "Speech model removed.")}>
        Remove
      </button>
    </div>
  ) : (
    <button
      type="button"
      className="btn"
      onClick={() =>
        run(async () => {
          setPercent(0);
          setStatus({ installed: false, downloading: true });
          try {
            await backend.downloadSpeechModel(model);
          } finally {
            await refresh();
          }
        }, "Speech model ready.")
      }
    >
      Download {model} model ({size})
    </button>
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
