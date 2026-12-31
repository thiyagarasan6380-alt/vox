import { AnimatePresence, motion } from "framer-motion";
import { ChevronDown, ChevronRight, Copy } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Line } from "../../hooks/useAssistant";
import { compact } from "../../services/text";

export default function Transcript({ log }: { log: Line[] }) {
  const [open, setOpen] = useState(true);
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => end.current?.scrollIntoView({ block: "nearest" }), [log, open]);

  return (
    <section className={`panel flex min-h-0 flex-col ${open ? "max-lg:h-72 lg:flex-1" : ""}`} aria-label="Transcript">
      <button className="label flex items-center justify-between" aria-expanded={open} onClick={() => setOpen(!open)}>
        Transcript {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
      </button>
      {open && (
        <div className="mt-3 min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
          {log.length === 0 && <p className="text-white/35">No conversation yet.</p>}
          <AnimatePresence initial={false}>
            {log.map((line) => (
              <motion.article key={line.key} initial={{ opacity: 0, x: -8 }} animate={{ opacity: 1, x: 0 }} className={`group border-l-2 pl-2 ${line.who === "neo" ? "border-neo" : "border-white/25"}`}>
                <p className="flex items-center justify-between text-[11px] tracking-widest text-white/35">
                  <span className={line.who === "neo" ? "text-neo" : ""}>{line.who === "neo" ? "NEO" : "SIR"}</span>
                  <span className="flex items-center gap-2">
                    <button className="opacity-0 group-hover:opacity-100 focus:opacity-100" aria-label="Copy" onClick={() => void navigator.clipboard.writeText(line.text).catch(console.error)}>
                      <Copy size={11} />
                    </button>
                    {line.at.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}
                  </span>
                </p>
                <p className="select-text whitespace-pre-line break-words">{compact(line.text)}</p>
              </motion.article>
            ))}
          </AnimatePresence>
          <div ref={end} />
        </div>
      )}
    </section>
  );
}
