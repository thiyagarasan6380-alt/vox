import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import ConfirmDialog from "../components/ConfirmDialog";
import { backend, HistoryEntry, Note, Prompt } from "../services/backend";

/** The database stores UTC; show the user's own time. */
const localTime = (utc: string) =>
  new Date(`${utc.replace(" ", "T")}Z`).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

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
      <h2 className="label">What Neo remembers</h2>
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

export default function Memory() {
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [prompt, setPrompt] = useState<Prompt>();
  const [error, setError] = useState("");
  const load = () => void backend.listHistory().then(setHistory).catch((e) => setError(String(e)));

  useEffect(() => {
    load();
    const stop = listen("vox://listening", load);
    return () => void stop.then((s) => s());
  }, []);

  return (
    <div className="space-y-4">
      {error && <p role="alert" className="card">{error}</p>}
      <Notes />
      <section className="card space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="label">Recent commands</h2>
          {history.length > 0 && (
            <button className="btn" onClick={() => backend.requestClearHistory().then(setPrompt).catch((e) => setError(String(e)))}>
              Delete history
            </button>
          )}
        </div>
        {history.length === 0 && <p className="text-white/45">Nothing yet.</p>}
        <ul className="space-y-3">
          {history.map((entry) => (
            <li key={entry.id} className="border-t border-neo/15 pt-2">
              <p>{entry.heard}</p>
              <p className="whitespace-pre-line text-white/60">{entry.result}</p>
              <p className="text-xs text-white/35">{localTime(entry.createdAt)} · {entry.source}</p>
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
            backend.confirmAction(prompt.id).then(load).catch((e) => setError(String(e)));
          }}
        />
      )}
    </div>
  );
}
