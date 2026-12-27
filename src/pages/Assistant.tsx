import { Mic, Square } from "lucide-react";
import { backend, ListeningStatus } from "../services/backend";

export default function Assistant({ status, level }: { status: ListeningStatus; level: number }) {
  const toggle = () => (status.listening ? backend.stopListening() : backend.startListening());

  return (
    <div className="flex h-full flex-col items-center justify-center gap-6 text-center">
      <button
        aria-label={status.listening ? "Stop listening" : "Start listening"}
        onClick={() => toggle().catch(console.error)}
        className={`rounded-full border p-10 transition-shadow duration-100 ${status.listening ? "border-white/60 bg-white/10" : "border-white/15 bg-white/5 hover:bg-white/10"}`}
        style={{ boxShadow: `0 0 0 ${level * 36}px rgba(255,255,255,0.08)` }}
      >
        {status.listening ? <Square size={44} strokeWidth={1.4} /> : <Mic size={44} strokeWidth={1.4} />}
      </button>
      <div role="status" className="select-text">
        <p className="text-lg">{status.listening ? "Listening" : "Ready"}</p>
        <p className="mt-1 text-sm text-white/50">
          {status.listening
            ? "Press the square or the shortcut to stop (30 seconds at most)."
            : status.message || "Press the microphone or the shortcut to record."}
        </p>
      </div>
      <p className="text-xs text-white/30">Speech is processed on this computer. Audio is not saved.</p>
    </div>
  );
}
