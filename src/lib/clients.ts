import { callStore } from "./store";

/** Mirrors `ClientFields` and `Client` in src-tauri/src/clients.rs. */
export type ClientKind = "person" | "company";

export type ClientFields = {
  kind: ClientKind;
  name: string;
  email: string | null;
  phone: string | null;
  address: string | null;
  notes: string | null;
  /** Person only. */
  cin: string | null;
  /** Company only, like the two below. */
  ice: string | null;
  rc: string | null;
  ifNumber: string | null;
};

export type Client = ClientFields & {
  id: number;
  /** UTC, as "2026-12-25T10:30:00Z". */
  createdAt: string;
};

/** The clients that match, or all of them when `query` is empty, in alphabetical order. */
export const listClients = (query: string) => callStore<Client[]>("list_clients", { query });

/** Changes the client `id`, or adds one when it is null. Rust checks the fields. */
export const saveClient = (id: number | null, fields: ClientFields) =>
  callStore<Client>("save_client", { id, fields });

export const deleteClient = (id: number) => callStore<void>("delete_client", { id });

export const KIND_NAMES: Record<ClientKind, string> = {
  person: "Personne physique",
  company: "Société",
};
