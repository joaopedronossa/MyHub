import { useLayoutEffect, useRef, type ReactNode } from "react";
import { X } from "lucide-react";

export function Modal({ title, drawer, onClose, children }: {
  title: string; drawer?: boolean; onClose: () => void; children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    dialog.querySelector<HTMLElement>("[data-initial-focus]")?.focus();
    return () => dialog.close();
  }, []);
  return (
    <dialog ref={ref} aria-label={title} onCancel={onClose}
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.nativeEvent.isComposing) {
          event.preventDefault();
          onClose();
        }
      }}
      className={`panel fixed w-[540px] max-w-full overflow-y-auto text-primary backdrop:bg-black/65 ${
        drawer ? "inset-y-0 right-0 ml-auto h-dvh max-h-dvh rounded-r-none" : "inset-0 m-auto max-h-[90dvh]"
      }`}>
      <div className="mb-5 flex items-center justify-between">
        <h2 className="panel-heading">{title}</h2>
        <button className="icon-button" aria-label="Fechar" onClick={onClose}><X size={18} /></button>
      </div>
      {children}
    </dialog>
  );
}
