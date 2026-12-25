import { type ReactNode, useState } from "react";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";
import { Dialog } from "./Dialog";

type Props = {
  title: string;
  /** What the red button does: "Supprimer". */
  action: string;
  /** Can refuse with a `StoreErrorCode`: the dialog then stays open and says why. */
  onConfirm: () => Promise<void> | void;
  onClose: () => void;
  children: ReactNode;
};

/** Asks before something that can't be undone. */
export function ConfirmDialog({ title, action, onConfirm, onClose, children }: Props) {
  const [error, setError] = useState<StoreErrorCode | null>(null);
  const [working, setWorking] = useState(false);

  async function confirm() {
    setWorking(true);
    try {
      await onConfirm();
    } catch (refused) {
      setError(refused as StoreErrorCode);
      setWorking(false);
    }
  }

  return (
    <Dialog title={title} onClose={onClose}>
      <p>{children}</p>
      {error && (
        <p className="message-error" role="alert">
          {storeErrorMessage(error)}
        </p>
      )}
      <div className="dialog-actions">
        <button type="button" className="button-secondary" onClick={onClose}>
          Annuler
        </button>
        <button type="button" className="button-danger" onClick={confirm} disabled={working}>
          {action}
        </button>
      </div>
    </Dialog>
  );
}
