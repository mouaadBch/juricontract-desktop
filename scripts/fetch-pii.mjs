// Downloads the model that finds personal data into src-tauri/pii/ (git-ignored).
// Run once per machine (and in CI) with `npm run fetch:pii`. The app itself never downloads anything.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { appDir, download, sha256 } from "./download.mjs";

/** newmean-pii "large" (Apache-2.0). The version must be the MODEL_VERSION of the newmean-pii crate, which checks these files again. */
const MODEL = "https://huggingface.co/newmean-ai/pii-large/resolve/v1.1.0";
const FILES = [
  { file: "tokenizer.web.json", sha256: "11838f41d00124e43170c8f4e6d025ac5ea301ffee40bc0508b1a412c4fbf11d" },
  { file: "onnx/model_q4e.onnx", sha256: "576a030d803517d21423a2dc97d7a83fcb68563eec768ee7fbb0d95da91def40" },
];

const outDir = appDir("pii");

for (const { file, sha256: expected } of FILES) {
  const outFile = join(outDir, file);
  if (existsSync(outFile) && sha256(readFileSync(outFile)) === expected) {
    console.log(`${file} already present`);
    continue;
  }
  mkdirSync(dirname(outFile), { recursive: true });
  writeFileSync(outFile, await download(`${MODEL}/${file}`, expected));
}
console.log(`Personal data model → ${outDir}`);
