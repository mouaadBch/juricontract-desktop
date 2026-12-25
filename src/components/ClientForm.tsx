import { Building2, User } from "lucide-react";
import { type FormEvent, type InputHTMLAttributes, useEffect, useId, useState } from "react";
import {
  type Client,
  type ClientFields,
  KIND_NAMES,
  saveClient,
} from "../lib/clients";
import { type StoreErrorCode, storeErrorMessage } from "../lib/store";
import { Dialog } from "./Dialog";

type Props = {
  /** The client to change, or null to add one. */
  client: Client | null;
  onSaved: (client: Client) => void;
  onClose: () => void;
};

const EMPTY: ClientFields = {
  kind: "person",
  name: "",
  email: null,
  phone: null,
  address: null,
  notes: null,
  cin: null,
  ice: null,
  rc: null,
  ifNumber: null,
};

/** The field each refusal is about. The others are shown under the form. */
const FIELD_OF: Partial<Record<StoreErrorCode, keyof ClientFields>> = {
  nameMissing: "name",
  emailInvalid: "email",
  iceInvalid: "ice",
};

export function ClientForm({ client, onSaved, onClose }: Props) {
  const [fields, setFields] = useState<ClientFields>(client ?? EMPTY);
  const [error, setError] = useState<StoreErrorCode | null>(null);
  const [saving, setSaving] = useState(false);
  const id = useId();

  // Not `autoFocus`: the dialog opens after it, and moves the keyboard to its first field.
  useEffect(() => document.getElementById(`${id}-name`)?.focus(), [id]);

  const set = (change: Partial<ClientFields>) => setFields((before) => ({ ...before, ...change }));

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSaving(true);
    setError(null);
    try {
      onSaved(await saveClient(client?.id ?? null, fields));
    } catch (refused) {
      setError(refused as StoreErrorCode);
      setSaving(false);
    }
  }

  function field(
    key: Exclude<keyof ClientFields, "kind">,
    label: string,
    maxLength: number,
    more: InputHTMLAttributes<HTMLInputElement> & { hint?: string } = {},
  ) {
    const { hint, ...input } = more;
    const wrong = error && FIELD_OF[error] === key ? storeErrorMessage(error) : null;
    const help = wrong ?? hint;
    return (
      <div className="field">
        <label htmlFor={`${id}-${key}`}>{label}</label>
        <input
          id={`${id}-${key}`}
          type="text"
          dir="auto"
          autoComplete="off"
          maxLength={maxLength}
          value={fields[key] ?? ""}
          onChange={(e) => set({ [key]: e.target.value })}
          aria-invalid={wrong ? true : undefined}
          aria-describedby={help ? `${id}-${key}-help` : undefined}
          {...input}
        />
        {help && (
          <p id={`${id}-${key}-help`} className={wrong ? "field-error" : "field-hint"} role={wrong ? "alert" : undefined}>
            {help}
          </p>
        )}
      </div>
    );
  }

  const company = fields.kind === "company";

  return (
    <Dialog title={client ? "Modifier le client" : "Nouveau client"} onClose={onClose}>
      {/* `noValidate`: Rust checks the fields, and the messages are ours. */}
      <form className="form" onSubmit={submit} noValidate>
        <div className="form-fields">
          <fieldset className="choices">
            <legend>Type de client</legend>
            {(["person", "company"] as const).map((kind) => {
              const Icon = kind === "person" ? User : Building2;
              return (
                <label key={kind} className="choice">
                  <input type="radio" name="kind" checked={fields.kind === kind} onChange={() => set({ kind })} />
                  <Icon className="icon" size={18} aria-hidden="true" />
                  {KIND_NAMES[kind]}
                </label>
              );
            })}
          </fieldset>

          {field("name", company ? "Raison sociale" : "Nom complet", 255)}
          {company ? (
            <div className="form-row">
              {/* Longer than 15: it is often pasted with spaces, which Rust takes out. */}
              {field("ice", "ICE", 30, { dir: "ltr", inputMode: "numeric", hint: "15 chiffres" })}
              {field("rc", "RC", 50, { dir: "ltr" })}
              {field("ifNumber", "IF", 50, { dir: "ltr", hint: "Identifiant fiscal" })}
            </div>
          ) : (
            field("cin", "CIN", 20, { dir: "ltr" })
          )}
          <div className="form-row">
            {field("email", "E-mail", 255, { dir: "ltr", type: "email" })}
            {field("phone", "Téléphone", 50, { dir: "ltr", type: "tel" })}
          </div>
          {field("address", "Adresse", 500)}
          <div className="field">
            <label htmlFor={`${id}-notes`}>Notes</label>
            <textarea
              id={`${id}-notes`}
              dir="auto"
              rows={2}
              maxLength={5000}
              value={fields.notes ?? ""}
              onChange={(e) => set({ notes: e.target.value })}
            />
          </div>
        </div>

        {error && !FIELD_OF[error] && (
          <p className="message-error" role="alert">
            {storeErrorMessage(error)}
          </p>
        )}
        <div className="dialog-actions">
          <button type="button" className="button-secondary" onClick={onClose}>
            Annuler
          </button>
          <button type="submit" className="button-primary" disabled={saving}>
            {client ? "Enregistrer" : "Créer le client"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
