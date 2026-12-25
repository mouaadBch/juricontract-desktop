import { Plus, Search } from "lucide-react";
import { type FormEvent, useEffect, useId, useState } from "react";
import { type Client, listClients } from "../lib/clients";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";
import { ClientForm } from "./ClientForm";
import { Dialog } from "./Dialog";

type ChosenClient = Pick<Client, "id" | "name">;

type Props = {
  /** What is filled in when it opens. */
  title: string;
  client: ChosenClient | null;
  /** Saves, or refuses with a `StoreErrorCode`. */
  onSave: (title: string, clientId: number) => Promise<void>;
  onClose: () => void;
};

/** The title of a contract, and the client it is saved under: one of the list, or a new one. */
export function SaveContractDialog({ title: firstTitle, client: firstClient, onSave, onClose }: Props) {
  const [title, setTitle] = useState(firstTitle);
  const [chosen, setChosen] = useState(firstClient);
  const [query, setQuery] = useState("");
  const [clients, setClients] = useState<Client[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<StoreErrorCode | null>(null);
  const id = useId();

  useEffect(() => {
    let current = true;
    listClients(query)
      .then((found) => current && setClients(found))
      .catch((refused: StoreErrorCode) => current && setError(refused));
    return () => {
      current = false;
    };
  }, [query, adding]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!chosen) return;
    setSaving(true);
    setError(null);
    try {
      await onSave(title, chosen.id);
    } catch (refused) {
      setError(refused as StoreErrorCode);
      setSaving(false);
    }
  }

  return (
    <>
      <Dialog title="Enregistrer le contrat" onClose={onClose}>
        <form className="form" onSubmit={submit} noValidate>
          <div className="form-fields">
            <div className="field">
              <label htmlFor={`${id}-title`}>Titre</label>
              <input
                id={`${id}-title`}
                type="text"
                dir="auto"
                autoComplete="off"
                maxLength={255}
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                aria-invalid={error === "titleMissing" || undefined}
              />
            </div>
            <fieldset className="client-choice">
              <legend>Client</legend>
              {/* Also when the search hides them from the list. */}
              <p className="client-chosen">
                {chosen ? <bdi>{chosen.name}</bdi> : "Choisissez un client dans la liste."}
              </p>
              <div className="search">
                <Search className="icon" size={16} aria-hidden="true" />
                <input
                  type="text"
                  dir="auto"
                  placeholder="Rechercher un client"
                  aria-label="Rechercher un client"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  // Enter would save under the client chosen before the search.
                  onKeyDown={(e) => e.key === "Enter" && e.preventDefault()}
                />
              </div>
              <div className="client-options card">
                {clients?.map((client) => (
                  <label key={client.id} className="client-option">
                    <input
                      type="radio"
                      name={`${id}-client`}
                      checked={client.id === chosen?.id}
                      onChange={() => setChosen(client)}
                    />
                    <bdi>{client.name}</bdi>
                  </label>
                ))}
                {clients?.length === 0 && (
                  <p className="quiet">
                    {query.trim() ? "Aucun client ne correspond." : "Aucun client pour l'instant : créez le premier."}
                  </p>
                )}
              </div>
              <button type="button" className="button-secondary" onClick={() => setAdding(true)}>
                <Plus className="icon" size={16} aria-hidden="true" />
                Nouveau client
              </button>
            </fieldset>
          </div>
          {error && (
            <p className="message-error" role="alert">
              {storeErrorMessage(error)}
            </p>
          )}
          <div className="dialog-actions">
            <button type="button" className="button-secondary" onClick={onClose}>
              Annuler
            </button>
            <button type="submit" className="button-primary" disabled={saving || !chosen}>
              Enregistrer
            </button>
          </div>
        </form>
      </Dialog>
      {adding && (
        <ClientForm
          client={null}
          onSaved={(client) => {
            setChosen(client);
            setQuery("");
            setAdding(false);
          }}
          onClose={() => setAdding(false)}
        />
      )}
    </>
  );
}
