import type { CoreState, Line } from "../../hooks/useAssistant";
import type { ListeningStatus } from "../../services/backend";
import { compact } from "../../services/text";

const TASK: Record<CoreState, string> = {
  standby: "Awaiting your word",
  listening: "Recording your voice",
  thinking: "Working on it",
  speaking: "Reporting",
};

export default function StatusPanel({ state, status, log }: { state: CoreState; status: ListeningStatus; log: Line[] }) {
  const latest = status.message || [...log].reverse().find((l) => l.who === "neo")?.text;
  return (
    <section className="panel flex min-h-32 flex-col gap-2 lg:min-h-0 lg:flex-1" aria-label="Assistant status">
      <h2 className="label">Assistant status</h2>
      <p className="flex justify-between"><span className="text-white/45">State</span><span className="font-hud text-xs tracking-widest text-neo uppercase">{state}</span></p>
      <p className="flex justify-between"><span className="text-white/45">Task</span><span>{TASK[state]}</span></p>
      <p className="text-white/45">Latest activity</p>
      <p role="status" className="min-h-0 flex-1 select-text overflow-y-auto whitespace-pre-line break-words">
        {latest ? compact(latest) : "Nothing yet. Ask me to do something, Sir."}
      </p>
    </section>
  );
}
