import { CircleAlert, FileText } from "lucide-react";
import { useEffect, useState } from "react";
import { type Contract, listContracts } from "../lib/contracts";
import { pickFiles } from "../lib/fileInfo";
import { longDate, type StoreErrorCode, storeErrorMessage } from "../lib/store";

/** How many contracts are offered: the others are found from their client. */
const RECENT = 6;

type Props = {
  /** Files are held over the window. */
  dragging: boolean;
  /** Why the last files or contract could not be opened. */
  error: string | null;
  onPaths: (paths: string[]) => void;
  onOpen: (contractId: number) => void;
  onClients: () => void;
};

/** Where the app starts: a new contract, or one of the last saved. */
export function HomeScreen({ dragging, error, onPaths, onOpen, onClients }: Props) {
  /** Null until they are read. */
  const [contracts, setContracts] = useState<Contract[] | null>(null);
  const [notRead, setNotRead] = useState<StoreErrorCode | null>(null);

  useEffect(() => {
    let current = true;
    listContracts("")
      .then((found) => current && setContracts(found.slice(0, RECENT)))
      .catch((refused: StoreErrorCode) => current && setNotRead(refused));
    return () => {
      current = false;
    };
  }, []);

  return (
    <main className="screen home">
      <section className={dragging ? "home-drop is-dragging" : "home-drop"} aria-label="Nouveau contrat">
        <div className="arch">
          {/* The arch of the logo. */}
          <svg viewBox="0 0 500 560" preserveAspectRatio="xMidYMax" aria-hidden="true">
            <path d="M250 8C268 44 300 62 334 84C378 112 398 142 398 184C452 188 492 224 492 280V552H8V280C8 224 48 188 102 184C102 142 122 112 166 84C200 62 232 44 250 8Z" />
          </svg>
          <FileText className="icon" size={56} strokeWidth={1.4} aria-hidden="true" />
          <h1>{dragging ? "Lâchez pour ouvrir" : "Déposez un contrat"}</h1>
          <p>Un PDF, un DOCX ou des photos, une par page. Il est lu ici, sans internet.</p>
          <button type="button" className="button-primary" onClick={async () => onPaths(await pickFiles())}>
            Choisir des fichiers
          </button>
        </div>
        {error && (
          <p className="message-error" role="alert">
            <CircleAlert className="icon" size={18} aria-hidden="true" />
            <span dir="auto">{error}</span>
          </p>
        )}
      </section>

      <section className="home-recent" aria-label="Contrats récents">
        <h2>Reprendre</h2>
        {notRead && (
          <p className="message-error" role="alert">
            {storeErrorMessage(notRead)}
          </p>
        )}
        {contracts?.length === 0 && <p className="quiet">Vos contrats enregistrés apparaîtront ici.</p>}
        <ul>
          {contracts?.map((contract) => (
            <li key={contract.id}>
              <button type="button" className="row" onClick={() => onOpen(contract.id)}>
                <span className="row-words">
                  <bdi className="row-name">{contract.title}</bdi>
                  <span className="row-detail">
                    <bdi>{contract.clientName}</bdi>, {longDate(contract.updatedAt)}
                  </span>
                </span>
                <ContractState reviewed={contract.reviewed} />
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="button-secondary" onClick={onClients}>
          Voir tous les clients
        </button>
      </section>
    </main>
  );
}

export function ContractState({ reviewed }: { reviewed: boolean }) {
  return (
    <span className={reviewed ? "contract-state is-reviewed" : "contract-state"}>{reviewed ? "Relu" : "À relire"}</span>
  );
}
