import { Camera, ImagePlus, Infinity as Loop, Mic, Navigation, Send, Square, X } from "lucide-react";
import { ChangeEvent, FormEvent, useRef, useState } from "react";
import { backend } from "../../services/backend";
import { toJpeg } from "../../services/image";

interface Props {
  listening: boolean;
  handsFree: boolean;
  busy: boolean;
  pilot: boolean;
  /** Who receives an attached picture; empty in Local mode. */
  seer: string;
  onPilot: () => void;
  onError: (message: string) => void;
}

export default function ControlBar({ listening, handsFree, busy, pilot, seer, onPilot, onError }: Props) {
  const [text, setText] = useState("");
  const mode = "btn flex items-center justify-center gap-2 font-hud text-[11px] tracking-[0.2em]";

  const [image, setImage] = useState<{ name: string; jpeg: string }>();
  const picker = useRef<HTMLInputElement>(null);

  const choose = () => {
    if (!seer) onError("Vision needs Hybrid or Online AI mode. Change it in the System monitor.");
    else picker.current?.click();
  };

  const picked = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    // So that choosing the same file again is noticed.
    event.target.value = "";
    if (!file) return;
    toJpeg(file)
      .then((jpeg) => setImage({ name: file.name, jpeg }))
      .catch(() => onError("That file could not be read as a picture."));
  };

  const send = (event: FormEvent) => {
    event.preventDefault();
    if (busy || (!text.trim() && !image)) return;
    const sending = image ? backend.askImage(text, image.jpeg) : backend.runText(text);
    sending
      .then(() => {
        setText("");
        setImage(undefined);
      })
      .catch((e) => onError(String(e)));
  };

  return (
    <footer className="space-y-2 border-t border-neo/25 p-3">
      <div className="mx-auto grid max-w-2xl grid-cols-3 gap-2">
        <button className={`${mode} ${handsFree ? "!border-neo !bg-neo text-black" : ""}`} aria-pressed={handsFree} title="Keep listening, and act on sentences that begin with Neo" onClick={() => backend.setHandsFree(!handsFree).catch((e) => onError(String(e)))}>
          <Loop size={14} /> HANDS-FREE {handsFree ? "ON" : "OFF"}
        </button>
        <button className={`${mode} ${image ? "!border-neo !bg-neo/20 text-neo" : ""}`} title="Ask about a picture file. The camera is not built yet." onClick={choose}>
          <Camera size={14} /> VISION
        </button>
        <button className={`${mode} ${pilot ? "!border-neo !bg-neo/20 text-neo shadow-[0_0_14px_rgb(255_75_53/0.35)]" : ""}`} aria-pressed={pilot} title="Whether commands may act on this computer" onClick={onPilot}>
          <Navigation size={14} /> PILOT {pilot ? "ON" : "OFF"}
        </button>
      </div>
      {image && (
        <p className="mx-auto flex max-w-2xl items-center gap-2 border border-neo/30 px-2 py-1">
          <span className="min-w-0 flex-1 truncate">
            {image.name} will be sent to {seer || "the online AI"} when you press Send
          </span>
          <button type="button" aria-label="Remove picture" onClick={() => setImage(undefined)}><X size={14} /></button>
        </p>
      )}
      <input ref={picker} type="file" accept="image/png,image/jpeg,image/webp" className="hidden" onChange={picked} />
      <form className="mx-auto flex max-w-2xl gap-2" onSubmit={send}>
        <button type="button" className={`btn !px-3 ${listening ? "!bg-neo text-black" : ""}`} aria-label={listening ? "Stop listening" : "Start listening"} onClick={() => (listening ? backend.stopListening() : backend.startListening()).catch((e) => onError(String(e)))}>
          {listening ? <Square size={16} /> : <Mic size={16} />}
        </button>
        <button type="button" className="btn !px-3" aria-label="Upload image" title="Attach a picture" onClick={choose}><ImagePlus size={16} /></button>
        <input className="field !mt-0 min-w-0 flex-1" aria-label="Command" placeholder={image ? "Ask about the picture, Sir…" : "Type a command or a question, Sir…"} value={text} onChange={(e) => setText(e.target.value)} />
        <button type="submit" className="btn !px-4" aria-label="Send" disabled={busy || (!text.trim() && !image)}><Send size={16} /></button>
      </form>
    </footer>
  );
}
