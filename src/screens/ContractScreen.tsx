import { CircleAlert } from "lucide-react";
import { type Ref, useEffect, useImperativeHandle, useRef, useState } from "react";
import { ChosenFiles } from "../components/ChosenFiles";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { LiveReading } from "../components/LiveReading";
import { OpenedContract } from "../components/OpenedContract";
import type { Client } from "../lib/clients";
import { openContract, type Saved } from "../lib/contracts";
import { extractText, follow, forgetContract, type Extraction, type LivePage } from "../lib/extraction";
import { errorMessage, isImage, selectFiles, type FileInfo, type SelectionError } from "../lib/fileInfo";
import { maskText } from "../lib/masking";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";

/** What the other screens can ask of this one, or have to tell it. */
export type ContractHandle = {
  /** A new contract, for a client if one is given. Answers why it was refused, or null. */
  start: (paths: string[], client: Client | null) => Promise<string | null>;
  /** Files dropped on this screen: more pages of a photographed contract, or another contract. */
  add: (paths: string[]) => void;
  open: (contractId: number) => void;
  contractDeleted: (contractId: number) => void;
  clientDeleted: (clientId: number) => void;
  clientChanged: (client: Client) => void;
};

type ForClient = Pick<Client, "id" | "name">;

type Props = {
  ref: Ref<ContractHandle>;
  /** False while another screen is in its place. */
  shown: boolean;
  /** Files are held over this screen. */
  dragging: boolean;
  /** This screen has something to show, or to ask. */
  onShow: () => void;
  /** Told when a contract is there, and when it is gone. */
  onChanged: (open: boolean) => void;
  /** A saved contract could not be opened, and why. */
  onNotOpened: (message: string) => void;
  /** Back to the client of the contract, or to the home screen. The contract stays open. */
  onBack: (clientId: number | null) => void;
};

const BUSY = "Un contrat est en cours de lecture. Attendez la fin, puis réessayez.";

/** One contract: its files, their reading, then the text to review and save. Or a saved one. */
export function ContractScreen({ ref, shown, dragging, onShow, onChanged, onNotOpened, onBack }: Props) {
  const [files, setFiles] = useState<FileInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  /** Files are being checked, or a saved contract opened. */
  const [checking, setChecking] = useState(false);
  const [opening, setOpening] = useState(false);
  const [extraction, setExtraction] = useState<Extraction | null>(null);
  /** The pages with placeholders, or null until they are ready. */
  const [masked, setMasked] = useState<string[] | null>(null);
  /** From the start of the reading until the text is masked. */
  const [reading, setReading] = useState(false);
  /** Null until the first message, and for stored text (DOCX, digital PDF), which sends none. */
  const [live, setLive] = useState<LivePage | null>(null);
  /** What the database has of this contract, or null when it was never saved. */
  const [saved, setSaved] = useState<Saved | null>(null);
  /** The client the user started this contract for. */
  const [forClient, setForClient] = useState<ForClient | null>(null);
  /** Closing the contract now would lose work of the user. */
  const [unsaved, setUnsaved] = useState(false);
  /** What the user asked for, waiting for them to accept that loss. */
  const [waiting, setWaiting] = useState<{ go: () => void } | null>(null);

  const isOpen = files.length > 0 || opening;
  const latest = useRef(onChanged);
  latest.current = onChanged;
  useEffect(() => latest.current(isOpen), [isOpen]);

  /** Any change to the files makes the text shown out of date. */
  async function changeFiles(next: FileInfo[]) {
    setFiles(next);
    setExtraction(null);
    setMasked(null);
    setSaved(null);
    setUnsaved(false);
    await forgetContract();
  }

  /** Does something that closes the contract, once the user agrees to lose what is not saved. */
  function closing(go: () => void) {
    if (unsaved) setWaiting({ go });
    else go();
  }

  async function readText(files: FileInfo[]) {
    setError(null);
    setLive(null);
    setReading(true);
    try {
      const read = await extractText(files, (progress) => setLive((now) => follow(now, progress)));
      setExtraction(read);
      setMasked(await maskText(read));
    } catch (refused) {
      setError(errorMessage(refused as SelectionError));
    } finally {
      setReading(false);
    }
  }

  async function addTo(current: FileInfo[], paths: string[], client: ForClient | null): Promise<string | null> {
    // Rust holds one contract at a time, and is filling it in.
    if (checking || reading) return BUSY;
    setError(null);
    setChecking(true);
    try {
      const next = await selectFiles(current, paths);
      onShow();
      closing(async () => {
        setForClient(client);
        await changeFiles(next);
        // Photos are put in order first. Anything else has nothing to choose.
        if (!isImage(next[0].kind)) await readText(next);
      });
      return null;
    } catch (refused) {
      // The current selection stays as it was.
      return errorMessage(refused as SelectionError);
    } finally {
      setChecking(false);
    }
  }

  async function open(id: number) {
    setError(null);
    setOpening(true);
    setChecking(true);
    try {
      // First of all the contract on screen goes: its corrections must never reach the next one.
      await changeFiles([]);
      const { extraction, ...opened } = await openContract(id);
      setFiles(opened.files);
      setExtraction(extraction);
      setMasked(opened.pages);
      setSaved(opened);
    } catch (refused) {
      onNotOpened(storeErrorMessage(refused as StoreErrorCode));
    } finally {
      setOpening(false);
      setChecking(false);
    }
  }

  useImperativeHandle(ref, () => ({
    start: (paths, client) => addTo([], paths, client),
    async add(paths) {
      // The files of a saved contract don't change: new ones start another contract.
      setError(await addTo(saved ? [] : files, paths, saved ? null : forClient));
    },
    open(id) {
      if (saved?.contract.id === id || checking) return;
      if (reading) return setError(BUSY);
      closing(() => open(id));
    },
    contractDeleted(id) {
      if (saved?.contract.id === id) changeFiles([]);
    },
    clientDeleted(id) {
      if (saved?.contract.clientId === id) changeFiles([]);
      if (forClient?.id === id) setForClient(null);
    },
    clientChanged({ id, name }) {
      if (saved?.contract.clientId === id) {
        setSaved({ ...saved, contract: { ...saved.contract, clientName: name } });
      }
      if (forClient?.id === id) setForClient({ id, name });
    },
  }));

  function savedNow(now: Saved) {
    setSaved(now);
    setFiles(now.files);
  }

  const showRefusal = (refused: SelectionError) => setError(errorMessage(refused));
  const notice = error && (
    <p className="message-error" role="alert">
      <CircleAlert className="icon" size={18} aria-hidden="true" />
      <span dir="auto">{error}</span>
    </p>
  );

  return (
    <>
      {opening && files.length === 0 && (
        <p className="opening" role="status">
          Ouverture du contrat…
        </p>
      )}
      {files.length > 0 &&
        (reading ? (
          <LiveReading files={files} live={live} masking={extraction !== null} notice={notice} />
        ) : extraction ? (
          <OpenedContract
            shown={shown}
            extraction={extraction}
            masked={masked}
            files={files}
            saved={saved}
            forClient={forClient}
            notice={notice}
            onFiles={(next) => closing(() => changeFiles(next))}
            onError={showRefusal}
            onSaved={savedNow}
            onUnsaved={setUnsaved}
            onBack={() => onBack(saved?.contract.clientId ?? null)}
          />
        ) : (
          <ChosenFiles
            files={files}
            notice={notice}
            busy={checking}
            onChange={changeFiles}
            onAdd={async (paths) => setError(await addTo(files, paths, forClient))}
            onError={showRefusal}
            onRead={() => readText(files)}
            onBack={() => onBack(null)}
          />
        ))}

      {dragging && !reading && (
        <div className="drop-over">
          <p>
            {!saved && isImage(files[0]?.kind ?? "pdf")
              ? "Lâchez pour ajouter ces pages"
              : "Lâchez pour ouvrir un autre contrat"}
          </p>
        </div>
      )}

      {waiting && (
        <ConfirmDialog
          title="Continuer sans enregistrer ?"
          action="Continuer sans enregistrer"
          onConfirm={() => {
            setWaiting(null);
            waiting.go();
          }}
          onClose={() => setWaiting(null)}
        >
          Le contrat ouvert a des corrections qui ne sont pas enregistrées. Elles seront perdues.
        </ConfirmDialog>
      )}
    </>
  );
}
