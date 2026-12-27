import { useEffect, useRef } from "react";
import { Prompt } from "../services/backend";

/** Asks before a risky action. Cancel has the focus, so Enter never confirms by accident. */
export default function ConfirmDialog({ prompt, onConfirm, onCancel }: { prompt: Prompt; onConfirm: () => void; onCancel: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);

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
      className="card m-auto max-w-xs !bg-[#17181c] text-sm text-inherit backdrop:bg-black/70"
    >
      <p className="break-words">{prompt.summary}</p>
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
