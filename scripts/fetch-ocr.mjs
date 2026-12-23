// Downloads the OCR models this app ships with into src-tauri/ocr/ (git-ignored).
// Run once per machine (and in CI) with `npm run fetch:ocr`. The app itself never downloads anything.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { appDir, download, sha256 } from "./download.mjs";

const TESSDATA = "https://raw.githubusercontent.com/tesseract-ocr/tessdata_best/e12c65a915945e4c28e237a9b52bc4a8f39a0cec";

/** All are free for commercial use (Apache-2.0; UVDoc is also published under MIT). File names must match the constants in src-tauri/src/ocr.rs. */
const MODELS = [
  {
    // PaddleOCR PP-OCRv6 small: finds the text lines.
    file: "pp-ocrv6_small_det.onnx",
    url: "https://github.com/GreatV/oar-ocr/releases/download/v0.7.0/pp-ocrv6_small_det.onnx",
    sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
  },
  {
    // UVDoc: flattens a photo of curved or folded paper.
    file: "uvdoc.onnx",
    url: "https://github.com/GreatV/oar-ocr/releases/download/v0.3.0/uvdoc.onnx",
    sha256: "1092557894d49644e7858b293df6cb9c873d53e51319b91a8614ca9c71686dc0",
  },
  {
    // Tesseract "best" models: read each line.
    file: "ara.traineddata",
    url: `${TESSDATA}/ara.traineddata`,
    sha256: "ab9d157d8e38ca00e7e39c7d5363a5239e053f5b0dbdb3167dde9d8124335896",
  },
  {
    file: "fra.traineddata",
    url: `${TESSDATA}/fra.traineddata`,
    sha256: "907743d98915c91a3906dfbf6e48b97598346698fe53aaa797e1a064ffcac913",
  },
];

const outDir = appDir("ocr");
mkdirSync(outDir, { recursive: true });

for (const { file, url, sha256: expected } of MODELS) {
  const outFile = join(outDir, file);
  if (existsSync(outFile) && sha256(readFileSync(outFile)) === expected) {
    console.log(`${file} already present`);
    continue;
  }
  writeFileSync(outFile, await download(url, expected));
}
console.log(`OCR models → ${outDir}`);
