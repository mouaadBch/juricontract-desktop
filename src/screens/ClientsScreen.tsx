import { CircleAlert, FileText, Pencil, Plus, Search, Trash2, TriangleAlert } from "lucide-react";
import { type RefObject, useCallback, useEffect, useState } from "react";
import { ClientForm } from "../components/ClientForm";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { type Client, deleteClient, KIND_NAMES, listClients } from "../lib/clients";
import { type Contract, deleteContract, listContracts } from "../lib/contracts";
import { pickFiles } from "../lib/fileInfo";
import { longDate, type StoreErrorCode, storeErrorMessage } from "../lib/store";
import type { ContractHandle } from "./ContractScreen";
import { ContractState } from "./HomeScreen";

type Props = {
  /** The client shown next to the list. Kept whole: a search can take them off the list. */
  chosen: Client | null;
  onChoose: (client: Client | null) => void;
  /** Opens a saved contract on its own screen. */
  onOpen: (contractId: number) => void;
  /** Starts a contract for a client. Answers why its files were refused, or null. */
  onNew: (paths: string[], client: Client) => Promise<string | null>;
  /** The contract screen, told of what changes here: the contract it shows can be one of these. */
  opened: RefObject<ContractHandle | null>;
};

type Open = "add" | "change" | "delete" | { contract: Contract } | null;

/** The clients saved on this computer: the list, and the one chosen next to it with their contracts. */
export function ClientsScreen({ chosen, onChoose, onOpen, onNew, opened }: Props) {
  const [query, setQuery] = useState("");
  /** Null until the first answer. Contracts are only listed for a search. */
  const [found, setFound] = useState<{ clients: Client[]; contracts: Contract[] } | null>(null);
  /** Those of the chosen client, null until they are read. */
  const [contracts, setContracts] = useState<{ of: number; list: Contract[] } | null>(null);
  const [open, setOpen] = useState<Open>(null);
  const [error, setError] = useState<StoreErrorCode | null>(null);
  /** Why the files of a new contract were refused. */
  const [refused, setRefused] = useState<string | null>(null);
  /** Goes up at each change, to read the lists again. */
  const [version, setVersion] = useState(0);
  const chosenId = chosen?.id;

  useEffect(() => {
    let current = true;
    const searching = query.trim() !== "";
    Promise.all([listClients(query), searching ? listContracts(query) : []])
      .then(([clients, contracts]) => {
        if (!current) return;
        setFound({ clients, contracts });
        setError(null);
      })
      .catch((refused: StoreErrorCode) => current && setError(refused));
    return () => {
      current = false;
    };
  }, [query, version]);

  useEffect(() => {
    if (chosenId === undefined) return;
    let current = true;
    listContracts("", chosenId)
      .then((list) => current && setContracts({ of: chosenId, list }))
      .catch((refused: StoreErrorCode) => current && setError(refused));
    return () => {
      current = false;
    };
  }, [chosenId, version]);
  const theirs = contracts?.of === chosenId ? (contracts?.list ?? null) : null;

  const close = useCallback(() => setOpen(null), []);

  function changed(client: Client | null) {
    onChoose(client);
    if (client) opened.current?.clientChanged(client);
    setOpen(null);
    setVersion((v) => v + 1);
  }

  return (
    <div className="screen clients">
      <aside className="clients-list" aria-label="Liste des clients">
        <div className="clients-top">
          <h1>Clients</h1>
          <button type="button" className="button-secondary" onClick={() => setOpen("add")}>
            <Plus className="icon" size={18} aria-hidden="true" />
            Nouveau client
          </button>
        </div>
        <div className="search" role="search">
          <Search className="icon" size={16} aria-hidden="true" />
          <input
            type="text"
            dir="auto"
            placeholder="Client ou contrat"
            aria-label="Rechercher un client ou un contrat"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && setQuery("")}
          />
          {query.trim() && found && (
            <span className="search-count">{found.clients.length + found.contracts.length}</span>
          )}
        </div>
        <div className="clients-found">
          {found && found.clients.length + found.contracts.length === 0 && (
            <p className="quiet">
              {query.trim() ? "Aucun client ni contrat ne correspond." : "Aucun client pour l'instant."}
            </p>
          )}
          <ul>
            {found?.clients.map((client) => (
              <li key={client.id}>
                <button
                  type="button"
                  className="row client-row"
                  aria-current={client.id === chosenId || undefined}
                  onClick={() => {
                    setRefused(null);
                    onChoose(client);
                  }}
                >
                  <span className="row-words">
                    <bdi className="row-name">{client.name}</bdi>
                    <span className="row-detail">{numberOf(client) ?? KIND_NAMES[client.kind]}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {found && found.contracts.length > 0 && (
            <>
              <h2>Contrats</h2>
              <ul>
                {found.contracts.map((contract) => (
                  <li key={contract.id}>
                    <button type="button" className="row client-row" onClick={() => onOpen(contract.id)}>
                      <FileText className="icon" size={18} aria-hidden="true" />
                      <span className="row-words">
                        <bdi className="row-name">{contract.title}</bdi>
                        <bdi className="row-detail">{contract.clientName}</bdi>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
        {/* To remove once the file is encrypted (src-tauri/src/db.rs). */}
        <p className="clients-warning">
          <TriangleAlert className="icon" size={18} aria-hidden="true" />
          Version de test : rien n'est encore chiffré. Enregistrez uniquement des données inventées.
        </p>
      </aside>

      <main className="client-side">
        {(error || refused) && (
          <p className="message-error" role="alert">
            <CircleAlert className="icon" size={18} aria-hidden="true" />
            {error ? storeErrorMessage(error) : refused}
          </p>
        )}
        {chosen ? (
          <>
            <ClientDetails
              client={chosen}
              onChange={() => setOpen("change")}
              // Not before their number is known: they would be deleted too.
              onDelete={theirs && (() => setOpen("delete"))}
              onNew={async () => {
                const paths = await pickFiles();
                if (paths.length > 0) setRefused(await onNew(paths, chosen));
              }}
            />
            <ClientContracts contracts={theirs} onOpen={onOpen} onDelete={(contract) => setOpen({ contract })} />
          </>
        ) : (
          <p className="clients-none">Choisissez un client pour voir ses coordonnées et ses contrats.</p>
        )}
      </main>

      {open === "add" && <ClientForm client={null} onSaved={changed} onClose={close} />}
      {open === "change" && chosen && <ClientForm client={chosen} onSaved={changed} onClose={close} />}
      {open === "delete" && chosen && theirs && (
        <ConfirmDialog
          title="Supprimer ce client ?"
          action="Supprimer"
          onConfirm={async () => {
            await deleteClient(chosen.id);
            opened.current?.clientDeleted(chosen.id);
            changed(null);
          }}
          onClose={close}
        >
          <bdi>{chosen.name}</bdi>
          {theirs.length === 0
            ? " sera supprimé de cet ordinateur. "
            : theirs.length === 1
              ? " et son contrat enregistré seront supprimés de cet ordinateur. "
              : ` et ses ${theirs.length} contrats enregistrés seront supprimés de cet ordinateur. `}
          Cette action est définitive.
        </ConfirmDialog>
      )}
      {open !== null && typeof open === "object" && (
        <ConfirmDialog
          title="Supprimer ce contrat ?"
          action="Supprimer"
          onConfirm={async () => {
            await deleteContract(open.contract.id);
            opened.current?.contractDeleted(open.contract.id);
            changed(chosen);
          }}
          onClose={close}
        >
          <bdi>{open.contract.title}</bdi>, son fichier d'origine et ses corrections seront supprimés de cet
          ordinateur. Cette action est définitive.
        </ConfirmDialog>
      )}
    </div>
  );
}

/** What tells apart two clients of the same name. */
const numberOf = (client: Client) =>
  client.ice ? `ICE ${client.ice}` : client.cin ? `CIN ${client.cin}` : client.phone;

type DetailsProps = { client: Client; onChange: () => void; onDelete: (() => void) | null; onNew: () => void };

function ClientDetails({ client, onChange, onDelete, onNew }: DetailsProps) {
  const details: [label: string, value: string | null, direction: "ltr" | "auto"][] = [
    ["CIN", client.cin, "ltr"],
    ["ICE", client.ice, "ltr"],
    ["RC", client.rc, "ltr"],
    ["IF", client.ifNumber, "ltr"],
    ["E-mail", client.email, "ltr"],
    ["Téléphone", client.phone, "ltr"],
    ["Adresse", client.address, "auto"],
    ["Notes", client.notes, "auto"],
  ];
  const filled = details.filter(([, value]) => value);

  return (
    <section className="client-details" aria-label="Client choisi">
      <div className="client-head">
        <div className="bar-title">
          <h2>
            <bdi>{client.name}</bdi>
          </h2>
          <p>
            {KIND_NAMES[client.kind]}, depuis le {longDate(client.createdAt)}
          </p>
        </div>
        <button type="button" className="button-secondary" onClick={onChange}>
          <Pencil className="icon" size={16} aria-hidden="true" />
          Modifier
        </button>
        <button
          type="button"
          className="button-icon"
          onClick={onDelete ?? undefined}
          disabled={!onDelete}
          aria-label="Supprimer le client"
          title="Supprimer"
        >
          <Trash2 size={18} aria-hidden="true" />
        </button>
        <button type="button" className="button-primary" onClick={onNew}>
          <Plus className="icon" size={18} aria-hidden="true" />
          Nouveau contrat
        </button>
      </div>
      {filled.length > 0 ? (
        <dl>
          {filled.map(([label, value, direction]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>
                <bdi dir={direction}>{value}</bdi>
              </dd>
            </div>
          ))}
        </dl>
      ) : (
        <p className="quiet">Aucune coordonnée enregistrée.</p>
      )}
    </section>
  );
}

type ContractsProps = {
  /** Null while they are read. */
  contracts: Contract[] | null;
  onOpen: (contractId: number) => void;
  onDelete: (contract: Contract) => void;
};

function ClientContracts({ contracts, onOpen, onDelete }: ContractsProps) {
  return (
    <section className="client-contracts" aria-label="Contrats du client">
      <h2>Contrats</h2>
      {contracts?.length === 0 && (
        <p className="quiet">Aucun contrat enregistré. Cliquez sur « Nouveau contrat » pour lire le premier.</p>
      )}
      {contracts && contracts.length > 0 && (
        <table>
          <thead>
            <tr>
              <th scope="col">Titre</th>
              <th scope="col">Enregistré le</th>
              <th scope="col">État</th>
              <th scope="col">
                <span className="visually-hidden">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {contracts.map((contract) => (
              <tr key={contract.id}>
                <th scope="row">
                  <button type="button" className="contract-link" onClick={() => onOpen(contract.id)}>
                    <bdi>{contract.title}</bdi>
                  </button>
                </th>
                <td>{longDate(contract.updatedAt)}</td>
                <td>
                  <ContractState reviewed={contract.reviewed} />
                </td>
                <td>
                  <button
                    type="button"
                    className="button-icon"
                    onClick={() => onDelete(contract)}
                    aria-label={`Supprimer ${contract.title}`}
                    title="Supprimer"
                  >
                    <Trash2 size={18} aria-hidden="true" />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
