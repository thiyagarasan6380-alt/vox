import { useEffect, useRef } from "react";
import { Prompt } from "../services/backend";

/** Asks before a risky action. Cancel has the focus, so Enter never confirms by accident. */
export default function ConfirmDialog({ prompt, onConfirm, onCancel }: { prompt: Prompt; onConfirm: () => void; onCancel: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);

  // A program to be run follows the question, after a blank line.
  const [question, ...rest] = prompt.summary.split("\n\n");
  const code = rest.join("\n\n");

  useEffect(() => {
    dialog.current?.showModal();
    cancel.current?.focus();
  }, [prompt.id]);

  return (
    <dialog
      ref={dialog}
      onCancel={(e) => {
        e.preventDefault();
        onCancel();
      }}
      className={`card m-auto !bg-[#0a0807] text-sm text-inherit backdrop:bg-black/70 ${code ? "w-[min(42rem,92vw)] max-w-none" : "max-w-xs"}`}
    >
      <p className="break-words">{question}</p>
      {code && <pre className="mt-3 max-h-[50vh] select-text overflow-auto border border-neo/25 bg-black p-2 font-mono text-xs">{code}</pre>}
      <div className="mt-4 flex justify-end gap-2">
        <button ref={cancel} type="button" className="btn" onClick={onCancel}>
          Cancel
        </button>
        <button type="button" className="btn text-red-300" onClick={onConfirm}>
          Confirm
        </button>
      </div>
    </dialog>
  );
}
