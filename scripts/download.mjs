// Shared by the `fetch:*` scripts: folders of src-tauri/, and downloads checked against a known SHA-256.
import { createHash } from "node:crypto";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** A folder of src-tauri/. */
export const appDir = (name) => join(dirname(dirname(fileURLToPath(import.meta.url))), "src-tauri", name);

export const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

/** The bytes of a file on the web. Stops the script if it can't be downloaded or isn't the expected one. */
export async function download(url, expected) {
  console.log(`Downloading ${url}`);
  const response = await fetch(url);
  if (!response.ok) {
    console.error(`Download failed: ${response.status} ${response.statusText}`);
    process.exit(1);
  }
  const bytes = Buffer.from(await response.arrayBuffer());
  const digest = sha256(bytes);
  if (digest !== expected) {
    console.error(`Checksum mismatch: expected ${expected}, got ${digest}`);
    process.exit(1);
  }
  return bytes;
}
