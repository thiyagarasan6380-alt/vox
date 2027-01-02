import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { backend, ListeningStatus } from "../services/backend";

export type CoreState = "standby" | "listening" | "thinking" | "speaking";

export interface Line {
  key: string;
  who: "you" | "neo";
  text: string;
  at: Date;
}

const exchange = (key: string, heard: string, reply: string, at: Date): Line[] => [
  { key: `${key}u`, who: "you", text: heard, at },
  { key: `${key}n`, who: "neo", text: reply, at },
];

/** Everything the interface knows about what the assistant is doing. Rust is the source. */
export function useAssistant() {
  const [status, setStatus] = useState<ListeningStatus>({ listening: false, message: "", transcript: null, confirm: null });
  const [level, setLevel] = useState(0);
  const [thinking, setThinking] = useState(false);
  const [speaking, setSpeaking] = useState(false);
  const [handsFree, setHandsFree] = useState(false);
  const [log, setLog] = useState<Line[]>([]);
  const [millis, setMillis] = useState<number>();

  const loadHistory = useCallback(() => {
    backend
      .listHistory()
      .then((entries) =>
        setLog(
          entries
            .slice(0, 30)
            .reverse()
            // The database stores UTC.
            .flatMap((e) => exchange(`h${e.id}`, e.heard, e.result, new Date(`${e.createdAt.replace(" ", "T")}Z`))),
        ),
      )
      .catch(console.error);
  }, []);

  useEffect(() => {
    let count = 0;
    const stops = [
      listen<ListeningStatus>("vox://listening", (e) => {
        setStatus(e.payload);
        setLevel(0);
        if (e.payload.listening) setSpeaking(false);
      }),
      listen<number>("vox://level", (e) => setLevel(e.payload)),
      listen<boolean>("vox://thinking", (e) => setThinking(e.payload)),
      listen<boolean>("vox://handsfree", (e) => setHandsFree(e.payload)),
      listen<boolean>("vox://speaking", (e) => setSpeaking(e.payload)),
      listen<{ heard: string; reply: string; millis: number }>("vox://reply", (e) => {
        count += 1;
        setMillis(e.payload.millis);
        setLog((old) => [...old, ...exchange(`s${count}`, e.payload.heard, e.payload.reply, new Date())].slice(-80));
      }),
    ];
    // Covers recording that began before the window finished loading.
    backend.listeningStatus().then(setStatus).catch(console.error);
    loadHistory();
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, [loadHistory]);

  const state: CoreState = status.listening ? "listening" : thinking ? "thinking" : speaking ? "speaking" : "standby";
  return { status, level, state, log, millis, loadHistory, handsFree };
}
