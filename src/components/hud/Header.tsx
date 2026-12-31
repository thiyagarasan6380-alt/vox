import { Database, Settings as Gear } from "lucide-react";
import { useEffect, useState } from "react";
import falcon from "../../assets/falcon.svg?no-inline";

export default function Header({ cloud, onMemory, onSettings }: { cloud: boolean; onMemory: () => void; onSettings: () => void }) {
  const [now, setNow] = useState(new Date());
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(timer);
  }, []);

  return (
    <header className="flex flex-wrap items-center justify-between gap-2 border-b border-neo/25 px-4 py-2">
      <div className="flex items-center gap-3">
        <img src={falcon} alt="" className="h-11 w-11" />
        <div>
          <h1 className="font-hud text-2xl font-bold tracking-[0.5em] text-neo [text-shadow:0_0_14px_rgb(255_75_53/0.7)]">N·E·O</h1>
          <p className="text-[10px] tracking-[0.35em] text-white/40">NEURAL INTERFACE · AUTOMATIC</p>
        </div>
      </div>
      <p className="hidden items-center gap-2 text-xs tracking-wider text-white/50 md:flex">
        <span className="h-1.5 w-1.5 rounded-full bg-neo shadow-[0_0_8px_#ff4b35]" />
        Private files stay here. Sir is asked first.
        {cloud && <span className="border border-neo/40 px-1.5 text-neo">CLOUD AI ON</span>}
      </p>
      <div className="flex items-center gap-3">
        <div className="text-right leading-tight">
          <p className="font-hud text-sm">{now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" })}</p>
          <p className="text-[11px] text-white/40">{now.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" })}</p>
        </div>
        <button className="btn !p-2" aria-label="Memory and history" title="Memory and history" onClick={onMemory}><Database size={16} /></button>
        <button className="btn !p-2" aria-label="Settings" title="Settings" onClick={onSettings}><Gear size={16} /></button>
      </div>
    </header>
  );
}
