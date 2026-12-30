import { motion } from "framer-motion";
import { X } from "lucide-react";
import { ReactNode, useEffect } from "react";

export default function Drawer({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  useEffect(() => {
    const escape = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [onClose]);

  return (
    <motion.div className="fixed inset-0 z-40 flex justify-end bg-black/70" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} onClick={onClose}>
      <motion.div
        role="dialog"
        aria-label={title}
        className="flex h-full w-full max-w-md flex-col border-l border-neo/40 bg-[#070505]"
        initial={{ x: 40 }}
        animate={{ x: 0 }}
        exit={{ x: 40 }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-neo/25 px-4 py-3">
          <h2 className="label">{title}</h2>
          <button className="btn !p-1.5" aria-label="Close" onClick={onClose}><X size={14} /></button>
        </div>
        <div className="flex-1 overflow-y-auto p-4">{children}</div>
      </motion.div>
    </motion.div>
  );
}
