import { Copy } from "lucide-react";
import { compact } from "../../services/text";

/** Text with fenced code blocks. Code keeps its indentation and can be copied. */
export default function Rich({ text }: { text: string }) {
  return (
    <>
      {text.split("```").map((part, i) => {
        if (i % 2 === 0) return part.trim() && <span key={i} className="block select-text whitespace-pre-line break-words">{compact(part.trim())}</span>;
        const code = part.replace(/^\w*\n/, "").replace(/\n$/, "");
        return (
          <span key={i} className="relative my-1 block border border-neo/25 bg-black">
            <button className="absolute right-1 top-1 text-neo/70" aria-label="Copy code" onClick={() => void navigator.clipboard.writeText(code).catch(console.error)}>
              <Copy size={12} />
            </button>
            <pre className="max-h-64 select-text overflow-auto p-2 pr-6 font-mono text-xs leading-snug">{code}</pre>
          </span>
        );
      })}
    </>
  );
}
