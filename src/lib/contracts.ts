import type { Extraction } from "./extraction";
import type { FileInfo } from "./fileInfo";
import { callStore } from "./store";

/** Mirrors `Contract`, `Details`, `Saved` and `Opened` in src-tauri/src/contracts.rs. */
export type Contract = {
  id: number;
  clientId: number;
  clientName: string;
  title: string;
  reviewed: boolean;
  /** UTC, as "2026-12-25T10:30:00Z". */
  createdAt: string;
  updatedAt: string;
};

type Details = Pick<Contract, "clientId" | "title" | "reviewed"> & Pick<Saved, "checked">;

export type Saved = {
  contract: Contract;
  /** The original files, now read from the database: the ones on disk are no longer needed. */
  files: FileInfo[];
  /** The masked pages that were saved. */
  pages: string[];
  /** The doubtful words the user found right, by their `key`. */
  checked: string[];
};

/** The contracts whose title or file names match, of one client or of all, the latest first. */
export const listContracts = (query: string, clientId: number | null = null) =>
  callStore<Contract[]>("list_contracts", { query, clientId });

/** Saves the contract on screen for the first time. Rust already has its masked text. */
export const addContract = (details: Details, files: FileInfo[], extraction: Extraction) =>
  callStore<Saved>("add_contract", {
    details,
    paths: files.map((f) => f.path),
    extraction: JSON.stringify(extraction),
  });

/** Saves the contract on screen again, with its corrections. */
export const updateContract = (id: number, details: Details) => callStore<Saved>("update_contract", { id, details });

/** Opens a saved contract in place of the one in Rust's memory. */
export async function openContract(id: number): Promise<Saved & { extraction: Extraction }> {
  const { extraction, ...saved } = await callStore<Saved & { extraction: string }>("open_contract", { id });
  return { ...saved, extraction: JSON.parse(extraction) as Extraction };
}

export const deleteContract = (id: number) => callStore<void>("delete_contract", { id });

/** Asks the user where to put a copy of a saved file. */
export const copySavedFile = (file: FileInfo) => callStore<void>("copy_saved_file", { path: file.path });
