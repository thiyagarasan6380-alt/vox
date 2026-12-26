import { Mic } from "lucide-react";

export default function Assistant({ activations }: { activations: number }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-6 text-center">
      {/* Changing the key restarts the animation on each activation. */}
      <div key={activations} className={`rounded-full border border-white/15 bg-white/5 p-10 ${activations ? "pulse" : ""}`}>
        <Mic size={44} strokeWidth={1.4} />
      </div>
      <div>
        <p className="text-lg">{activations ? "Activated" : "Ready"}</p>
        <p className="mt-1 text-sm text-white/50">Voice input is not built yet (steps 6 and 7).</p>
      </div>
    </div>
  );
}
