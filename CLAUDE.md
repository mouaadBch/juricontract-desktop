# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

JuriContrat Desktop is an offline privacy tool for JuriContrat (Moroccan-law contract analysis). The user opens a contract (PDF, DOCX, PNG, JPG, WEBP), and the app extracts its text, runs OCR when needed and anonymizes it **on the laptop, without network**. Only when the user clicks "Open in JuriContrat" does the anonymized text leave the machine, to the web app.

Related repos (siblings of this folder): `../contralyse-frontend` (the React web app at juricontrat.ma, receives the handoff) and `../contralyse-backend` (the shared API). The Expo mobile app (`../contralyse-app`) is separate and not involved here.

## The privacy rule (never break it)

1. The original file, its extracted text and the placeholder table (`[PERSON_1]` → real name) never leave the laptop. No network call may carry them: no telemetry, no crash report with document content, no model download at runtime.
2. Only the anonymized text crosses to the web app, and only after the user reviewed it and clicked "Open in JuriContrat".
3. Models (OCR, PII) are bundled with the app, never downloaded when the app runs.
4. Real values are put back (re-identification) locally, never on the server.

## Commands

1. `npm run fetch:pdfium` — once per machine (and in CI): downloads the pinned pdfium library into `src-tauri/pdfium/` (git-ignored, checksum-verified). Builds and the PDF tests need it.
2. `npm run tauri dev` — run the app (Vite on port 1420 + the Rust app; reloads on save).
3. `npm run check-all` — TypeScript typecheck, `cargo fmt --check` and `cargo clippy -D warnings`. Run it before declaring work done.
4. `cargo test --manifest-path src-tauri/Cargo.toml` — Rust tests.
5. `npm run tauri build` — installers into `src-tauri/target/release/bundle/` (Linux only from this machine; Windows/macOS need CI).
6. `npx tauri icon app-icon.png` — regenerate every icon from the 1024×1024 source, then delete the `android/` and `ios/` folders it creates in `src-tauri/icons/` (desktop only).

## Architecture

Tauri 2: a React + TypeScript UI (`src/`, Vite) in the OS webview, and a Rust process (`src-tauri/`) for everything heavy.

1. **React** picks the file, shows progress, and hosts the review screen where the user confirms or fixes what was masked. It calls Rust with `invoke("command_name", args)`.
2. **Rust** does all document work, off the UI thread: file → text → OCR → anonymization. Commands live in `src-tauri/src/` and must be registered in `generate_handler![...]` in [src-tauri/src/lib.rs](src-tauri/src/lib.rs).
3. **Permissions**: Tauri blocks OS access by default; each plugin's permission goes in [src-tauri/capabilities/default.json](src-tauri/capabilities/default.json). A plugin call that fails silently usually lacks its permission there.
4. **Config**: [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json). The `identifier` `ma.juricontrat.desktop` must never change (it names the app data folder and the update channel).

### Pipeline

Decided with the owner on 2026-12-22. Items marked **Built.** exist; the rest is planned. Update this section as pieces land.

1. **Built.** Digital PDF and DOCX → text, no OCR ([src-tauri/src/extract.rs](src-tauri/src/extract.rs)). DOCX: `zip` + `quick-xml` on `word/document.xml`. PDF: pdfium gives each character with its position, and [src-tauri/src/pdf_layout.rs](src-tauri/src/pdf_layout.rs) rebuilds lines, right-to-left order, embedded number/Latin runs and paragraphs (pdfium's own text output breaks Arabic). Its thresholds were measured on LibreOffice exports; retune them on real contracts. Pages with under 20 visible characters are marked `needsOcr`. The crate's `pdfium_*` feature must match the library version pinned in [scripts/fetch-pdfium.mjs](scripts/fetch-pdfium.mjs).
2. Images and scanned PDF pages → OCR in Rust: PaddleOCR ONNX models through `ort` (Arabic + Latin). Tesseract is the fallback. No Python sidecar unless a test proves Rust can't reach the needed Arabic quality.
3. Anonymization → `newmean-pii` Rust crate (pinned version, model files bundled), with its vault for numbered placeholders, plus our own `regex` layer for Moroccan IDs (CIN, ICE, RC, IF, CNSS, 24-digit RIB, phone formats) and `allow` lists for names that must stay (courts, Bank Al-Maghrib, Dahir…).
4. Review screen → user confirms or edits the masks before anything is sent.
5. Handoff → "Open in JuriContrat" sends the anonymized text to the web app (needs a new entry point in `../contralyse-frontend`); backend agents must keep placeholders unchanged.

## Conventions

1. Test contracts live in [src-tauri/tests/fixtures/](src-tauri/tests/fixtures/) (fake names and numbers only): each PDF is an export of the DOCX of the same name, and the tests check both give the same text. `cargo test --manifest-path src-tauri/Cargo.toml print_fixtures -- --ignored --nocapture` prints what the app extracts from each.
2. Contracts are in Arabic and French (sometimes both); test every text feature with both, including RTL display.
3. Brand colors and light/dark come from the web app's tokens (`../contralyse-frontend/src/index.css`); they are CSS variables in [src/App.css](src/App.css).
4. TypeScript is `strict` here (unlike the web app); keep it.
5. Rust: code must pass `cargo fmt` and `cargo clippy -D warnings`. Return `Result<T, String>` (or a serializable error) from commands so React gets a readable error, never `unwrap()` on user input or files.

## Response Style

1. Answer first, in one or two sentences. Details come after, only if needed.
2. Use numbered lists for anything with more than one part — steps, options, findings, trade-offs.
3. One idea per numbered line. No line longer than two sentences.
4. Skip preamble and closing summaries that repeat what was just said.
5. The owner is new to Rust and desktop apps: define a Rust or Tauri term in a few words the first time it appears. Explain code only where it is non-obvious.
6. Group related file paths, commands, or names under a single numbered item.
7. State assumptions and uncertainty explicitly as their own numbered item.
8. No emoji, no decorative headers, no restating the request back.
9. If the answer needs more than 10 numbered items, split it into labeled sections with numbering restarting in each.

## Ending a Task

1. If any file in the project was created, edited, or deleted, end the response with a single-line commit message and nothing after it.
2. Format: `type(scope): summary` — imperative mood, lowercase, under 72 characters, no trailing period.
3. Types: feat, fix, refactor, docs, test, chore, perf, style.
4. One commit line per response, covering all changes made in that response.
5. Do not run `git commit` unless explicitly asked — only supply the message.
