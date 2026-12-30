import { Camera, ImagePlus, Infinity as Loop, Mic, Navigation, Send, Square } from "lucide-react";
import { FormEvent, useState } from "react";
import { backend } from "../../services/backend";

interface Props {
  listening: boolean;
  busy: boolean;
  pilot: boolean;
  onPilot: () => void;
  onError: (message: string) => void;
}

export default function ControlBar({ listening, busy, pilot, onPilot, onError }: Props) {
  const [text, setText] = useState("");
  const mode = "btn flex items-center justify-center gap-2 font-hud text-[11px] tracking-[0.2em]";

  const send = (event: FormEvent) => {
    event.preventDefault();
    if (!text.trim()) return;
    backend.runText(text).then(() => setText("")).catch((e) => onError(String(e)));
  };

  return (
    <footer className="space-y-2 border-t border-neo/25 p-3">
      <div className="mx-auto grid max-w-2xl grid-cols-3 gap-2">
        <button className={mode} disabled title="Continuous conversation is not built yet"><Loop size={14} /> HANDS-FREE <small>SOON</small></button>
        <button className={mode} disabled title="Camera and image understanding are not built yet"><Camera size={14} /> VISION <small>SOON</small></button>
        <button className={`${mode} ${pilot ? "!border-neo !bg-neo/20 text-neo shadow-[0_0_14px_rgb(255_75_53/0.35)]" : ""}`} aria-pressed={pilot} title="Whether commands may act on this computer" onClick={onPilot}>
          <Navigation size={14} /> PILOT {pilot ? "ON" : "OFF"}
        </button>
      </div>
      <form className="mx-auto flex max-w-2xl gap-2" onSubmit={send}>
        <button type="button" className={`btn !px-3 ${listening ? "!bg-neo text-black" : ""}`} aria-label={listening ? "Stop listening" : "Start listening"} onClick={() => (listening ? backend.stopListening() : backend.startListening()).catch((e) => onError(String(e)))}>
          {listening ? <Square size={16} /> : <Mic size={16} />}
        </button>
        <button type="button" className="btn !px-3" disabled aria-label="Upload image" title="Image understanding is not built yet"><ImagePlus size={16} /></button>
        <input className="field !mt-0 min-w-0 flex-1" aria-label="Command" placeholder="Type a command or a question, Sir…" value={text} onChange={(e) => setText(e.target.value)} />
        <button type="submit" className="btn !px-4" aria-label="Send" disabled={busy || !text.trim()}><Send size={16} /></button>
      </form>
    </footer>
  );
}
