// Downloads the pdfium library this app ships with into src-tauri/pdfium/ (git-ignored).
// Run once per machine (and in CI) with `npm run fetch:pdfium`.
// The version must match the `pdfium_*` API feature of the pdfium-render crate in src-tauri/Cargo.toml.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { appDir, download } from "./download.mjs";

const VERSION = "chromium/8179";

/** The same file for both kinds of Mac. */
const MAC = {
  asset: "pdfium-mac-univ.tgz",
  sha256: "7512d05e5efdb977f00148b9325ebd788ec936a84751cb945c7135c6a2525383",
  file: "lib/libpdfium.dylib",
};

/** Per OS: release asset, its SHA-256, and where the library sits inside the archive. */
const TARGETS = {
  "linux-x64": {
    asset: "pdfium-linux-x64.tgz",
    sha256: "b4766a6bf2856efbcc6c3cc7d6ae9022bdc6bb36ddc1acdd92d1f1873f773f4b",
    file: "lib/libpdfium.so",
  },
  "darwin-arm64": MAC,
  "darwin-x64": MAC,
  "win32-x64": {
    asset: "pdfium-win-x64.tgz",
    sha256: "836a77c9053f624839c66010cddea7b675628a36b8831d2330178bb169d241b6",
    file: "bin/pdfium.dll",
  },
};

const key = `${process.platform}-${process.arch}`;
const target = TARGETS[key];
if (!target) {
  console.error(`No pdfium build configured for ${key}.`);
  process.exit(1);
}

const outDir = appDir("pdfium");
const outFile = join(outDir, basename(target.file));
if (existsSync(outFile) && !process.argv.includes("--force")) {
  console.log(`pdfium already present: ${outFile} (use --force to download again)`);
  process.exit(0);
}

const url = `https://github.com/bblanchon/pdfium-binaries/releases/download/${encodeURIComponent(VERSION)}/${target.asset}`;
const archive = await download(url, target.sha256);

const work = mkdtempSync(join(tmpdir(), "pdfium-"));
try {
  writeFileSync(join(work, target.asset), archive);
  // Run inside the folder: some versions of tar take the "C:" of a Windows path for another computer.
  execFileSync("tar", ["-xzf", target.asset, target.file], { cwd: work });
  mkdirSync(outDir, { recursive: true });
  copyFileSync(join(work, target.file), outFile);
} finally {
  rmSync(work, { recursive: true, force: true });
}
console.log(`pdfium ${VERSION} → ${outFile}`);
