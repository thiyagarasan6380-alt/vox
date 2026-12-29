import { Copy, Mic, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { backend, ListeningStatus } from "../services/backend";

export default function Assistant({ status, level }: { status: ListeningStatus; level: number }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => setCopied(false), [status.transcript]);
  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(() => setCopied(true)).catch(console.error);
  const toggle = () => (status.listening ? backend.stopListening() : backend.startListening());

  return (
    <div className="flex min-h-full flex-col items-center justify-center gap-6 text-center">
      <button
        aria-label={status.listening ? "Stop listening" : "Start listening"}
        onClick={() => toggle().catch(console.error)}
        className={`rounded-full border p-10 transition-shadow duration-100 ${status.listening ? "border-white/60 bg-white/10" : "border-white/15 bg-white/5 hover:bg-white/10"}`}
        style={{ boxShadow: `0 0 0 ${level * 36}px rgba(255,255,255,0.08)` }}
      >
        {status.listening ? <Square size={44} strokeWidth={1.4} /> : <Mic size={44} strokeWidth={1.4} />}
      </button>
      <div role="status" className="w-full">
        <p className="text-lg">{status.listening ? "Listening" : "Ready"}</p>
        <p className={`mt-1 select-text whitespace-pre-line break-words text-sm text-white/60 ${status.message.includes("\n") ? "text-left" : ""}`}>
          {status.listening
            ? "Press the square or the shortcut to stop (30 seconds at most)."
            : status.message || "Press the microphone or the shortcut to record."}
        </p>
      </div>
      {!status.listening && status.message.includes("\n") && (
        <button type="button" className="btn inline-flex items-center gap-2 text-sm" onClick={() => copy(status.message)}>
          <Copy size={14} />
          Copy answer
        </button>
      )}
      {status.transcript && (
        <section aria-label="Transcript" className="card w-full text-left">
          <p className="mb-2 text-xs text-white/40">You said</p>
          <p className="max-h-32 select-text overflow-y-auto break-words text-base">{status.transcript}</p>
          <button type="button" className="btn mt-3 inline-flex items-center gap-2 text-sm" onClick={() => copy(status.transcript ?? "")}>
            <Copy size={14} />
            {copied ? "Copied" : "Copy"}
          </button>
        </section>
      )}
      <p className="text-xs text-white/30">Speech is processed on this computer. Audio is not saved.</p>
    </div>
  );
}
