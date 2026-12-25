import { type ReactNode, useEffect, useId, useRef } from "react";

type Props = {
  title: string;
  /** Called when the user closes it with Escape. Take the dialog off the screen then. */
  onClose: () => void;
  children: ReactNode;
};

/** A small window over the app. A click outside doesn't close it: what was typed would be lost. */
export function Dialog({ title, onClose, children }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const window = dialog.current;
    window?.showModal();
    // Closing it, not only taking it away, gives the keyboard back to the button that opened it.
    return () => window?.close();
  }, []);

  /** Only when the user closed it: in development React opens it, closes it and opens it again. */
  function closed() {
    if (dialog.current && !dialog.current.open) onClose();
  }

  return (
    <dialog ref={dialog} className="dialog" aria-labelledby={titleId} onClose={closed}>
      <h2 id={titleId}>{title}</h2>
      {children}
    </dialog>
  );
}
