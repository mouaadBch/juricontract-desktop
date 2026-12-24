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
2. `npm run fetch:ocr` — same, for the OCR models in `src-tauri/ocr/` (page flattener, line detector, Tesseract Arabic + French). The first Rust build also compiles Tesseract from source: it needs CMake and a C++ compiler.
3. `npm run fetch:pii` — same, for the personal data model in `src-tauri/pii/` (16 MB).
4. `npm run tauri dev` — run the app (Vite on port 1420 + the Rust app; reloads on save).
5. `npm run check-all` — TypeScript typecheck, `cargo fmt --check` and `cargo clippy -D warnings`. Run it before declaring work done.
6. `cargo test --manifest-path src-tauri/Cargo.toml` — Rust tests.
7. `NO_STRIP=true npm run tauri build -- --bundles appimage` — the Linux version, one file that runs without installation (AppImage only, on purpose), into `src-tauri/target/release/bundle/`. Windows, Mac and Linux installers come from GitHub Actions ([.github/workflows/build.yml](.github/workflows/build.yml)): run it by hand, or push a `build/*` branch; it also runs the Rust tests on each system.
   - Linux: built on Ubuntu 24.04, so it needs a system from 2024 or later (glibc 2.39, a limit of the OCR runtime). `NO_STRIP` is only for building on Fedora, whose libraries the packaging tool can't shrink.
   - Windows: the OCR runtime needs Microsoft's C++ runtime DLLs, so they are shipped with the app (`bundleVCRuntime`, with `staticVCRuntime` off). Give C++ libraries file contents or a Rust reader, never a path: they can't open accents or the `\\?\C:\…` form there.
   - Mac: Apple chips only, macOS 13.4 or later (limits of the OCR runtime). GitHub is often short of Mac computers: [.github/workflows/retry-mac.yml](.github/workflows/retry-mac.yml) asks again, and [codemagic.yaml](codemagic.yaml) builds the same version on codemagic.io (250 free minutes per month, started by hand). Test builds aren't signed by Apple (`signingIdentity: "-"`); before a release, use a real certificate and turn `hardenedRuntime` back on.
8. `npx tauri icon app-icon.png` — regenerate every icon from the 1024×1024 source, then delete what `bundle.icon` in `tauri.conf.json` doesn't list: `android/`, `ios/`, `Square*.png`, `StoreLogo.png` and `64x64.png` (keep `icon.png`).

## Architecture

Tauri 2: a React + TypeScript UI (`src/`, Vite) in the OS webview, and a Rust process (`src-tauri/`) for everything heavy.

1. **React** picks the file, shows progress, and hosts the review screen where the user confirms or fixes what was masked. It calls Rust with `callRust("command_name", args)` ([src/lib/fileInfo.ts](src/lib/fileInfo.ts)), which turns every refusal into a `SelectionError` with a French message.
2. **Rust** does all document work, off the UI thread: file → text → OCR → anonymization. Commands live in `src-tauri/src/` and must be registered in `generate_handler![...]` in [src-tauri/src/lib.rs](src-tauri/src/lib.rs).
3. **Permissions**: Tauri blocks OS access by default; each plugin's permission goes in [src-tauri/capabilities/default.json](src-tauri/capabilities/default.json). A plugin call that fails silently usually lacks its permission there. Plugins used from Rust only (`opener`) need none.
4. **Config**: [src-tauri/tauri.conf.json](src-tauri/tauri.conf.json). The `identifier` `ma.juricontrat.desktop` must never change (it names the app data folder and the update channel).

### Pipeline

Decided with the owner on 2026-12-22. Items marked **Built.** exist; the rest is planned. Update this section as pieces land.

1. **Built.** Digital PDF and DOCX → text, no OCR ([src-tauri/src/extract.rs](src-tauri/src/extract.rs)). DOCX ([src-tauri/src/docx.rs](src-tauri/src/docx.rs)): `zip` + `quick-xml` on `word/document.xml`. PDF: pdfium gives each character with its position, and [src-tauri/src/pdf_layout.rs](src-tauri/src/pdf_layout.rs) rebuilds lines, right-to-left order, embedded number/Latin runs and paragraphs (pdfium's own text output breaks Arabic). Its thresholds were measured on LibreOffice exports; retune them on real contracts. A page with almost no stored text (under 20 visible characters, or under 60 when a picture covers it, because scanning apps add a line such as "Scanned with CamScanner") is a scan: it is drawn at the scan's own resolution and goes through OCR. The crate's `pdfium_*` feature must match the library version pinned in [scripts/fetch-pdfium.mjs](scripts/fetch-pdfium.mjs).
2. **Built.** Photos and scanned PDF pages → text. OCR ([src-tauri/src/ocr.rs](src-tauri/src/ocr.rs)) combines two engines, chosen by measurement on Arabic and French contracts: PaddleOCR's PP-OCRv6 small detector (`oar-ocr`, ONNX Runtime) finds the lines, and Tesseract (`tesseract-rs`, "best" models) reads each one. Don't swap in PaddleOCR's Arabic recognizer (it drops digits and Latin letters in Arabic lines) or Tesseract's own page layout (it loses lines on tilted photos). A photo of paper is cleaned first: UVDoc (`uvdoc.onnx`, through `oar-ocr`) flattens the page and [src-tauri/src/photo_prep.rs](src-tauri/src/photo_prep.rs) takes out shadows. Flattening harms pages that are already flat (98.6% → 96% of words), so evenly lit pages (scans, screenshots) are read as they are, and photos are read twice (light only, then flat + light). The version kept is the one with the most well-read text, not the best average confidence, which stays high when whole lines are missing. The detector's box threshold is 0.45: at the default 0.6, curved lines disappear. Known limit: words printed right on a dark fold are lost. Each line is read once in Arabic and once in French, and [src-tauri/src/ocr_merge.rs](src-tauri/src/ocr_merge.rs) picks the better reading of each word. Never load `ara+fra` together: the languages then steal each other's words (مغربي → `420`, `Idrissi` → `١0655`). Lines read poorly get a second try in raw-line mode. [src-tauri/src/ocr_layout.rs](src-tauri/src/ocr_layout.rs) orders words and lines. Photos whose lines are under 25 pixels high are marked `tooSmall` and the UI asks for a sharper one. While a page is read, Rust sends each real stage through a Tauri `Channel` (`Step` in ocr.rs: the clean picture, the frames, then each line's text), `follow` in [src/lib/extraction.ts](src/lib/extraction.ts) puts them together and [src/components/LiveReading.tsx](src/components/LiveReading.tsx) animates them. The animations never delay the reading or the result, and show nothing Rust has not done. The result shows the picture that was read next to its lines, with a frame around each (`good`, `check`, `unread`); a green frame can still hide a mistake, so never tell the user it is correct. Those pictures stay in memory (`ReadPhotos`), never on disk, and are dropped when the selection changes. Known weak spot: on small images, Latin letters of a CIN can still be read as digits (`CD654321` → `00654321`), so the Moroccan ID rules must also use the label before the number.
3. **Built.** Anonymization ([src-tauri/src/anonymize.rs](src-tauri/src/anonymize.rs)): the `newmean-pii` crate (pinned; its model version must match [scripts/fetch-pii.mjs](scripts/fetch-pii.mjs)) finds personal data, and its vault turns each value into a numbered placeholder. Use the "large" model: "medium" hides law numbers. The model reads pages in parallel, then all pages are masked twice with one vault, so a value found on a later page is also hidden on earlier ones. Titles (M., Mme, السيد) are left out of names, or one person would get two placeholders. The vault stays in Rust memory (`PlaceholderTable`): never log it or write it to disk, and send React only the value of the placeholder the user clicked on (`hidden_value`); it is dropped when the selection changes. React calls `mask_text` right after `extract_text`; if it fails, the screen says the text is not masked. The model misses values, so the UI never says "anonymous". The vault gives a name back in the first letter case it saw (`KARIM` can come back as `Karim`).
   **Built.** Our own rules on top: [src-tauri/src/moroccan_rules.rs](src-tauri/src/moroccan_rules.rs) finds what the model misses (CIN, ICE, RC, IF, CNSS, TP, land titles, passports, RIB, phones, companies before SARL / ش.م.م, names in capitals next to a name), mostly from the words before a value, so OCR mistakes are caught too. [src-tauri/src/addresses.rs](src-tauri/src/addresses.rs) finds Arabic and French addresses. [src-tauri/src/visible_words.rs](src-tauri/src/visible_words.rs) keeps readable what the model hides by mistake (party roles, headings, institutions, law numbers, amounts, a city alone). `find_in` in anonymize.rs combines them. When a contract shows a miss or a wrong mask, add the sentence, with invented data, to the tests of one of these three files first. Examples in comments are invented too: never copy a name or a number from a real contract. Known weak spots: PDFs whose stored text has no spaces, badly read scans, and a company name with no legal form after it.
4. **Built.** Review and editing ([src-tauri/src/review.rs](src-tauri/src/review.rs), [src/lib/review.ts](src/lib/review.ts), [src/components/MaskReview.tsx](src/components/MaskReview.tsx), [src/components/PageEditor.tsx](src/components/PageEditor.tsx)): the masked text is a small Tiptap editor, one per page, text only on purpose (no bold, no tables: the layout isn't kept). A placeholder is one locked block that can be deleted but not typed into.
   - Typing: after a short pause React sends the masked pages (`edit_text`). Rust puts the real values back, runs the model on the changed pages and returns them masked again. A value the user chose to show is never hidden again by this check.
   - Corrections: a click on a placeholder shows its value and can show it everywhere (`show_value`); selected text is made longer to whole words (`wholeWords` in [src/lib/masking.ts](src/lib/masking.ts)) and hidden everywhere (`hide_text`), without running the model. A value the library can't find again is refused (`notHidden`): never let the user believe something is hidden when it is not.
   - Undo and redo cover typing and corrections together, and live in `PlaceholderTable` in Rust. Don't add Tiptap's own history: it would bring back text with old placeholders.
   - "J'ai tout relu" is off while typed text is unchecked and cancelled by any later change; the handoff (step 5) must require it, so move that state up to App.tsx then. "Original" stays read-only.
5. Handoff → "Open in JuriContrat" sends the anonymized text to the web app (needs a new entry point in `../contralyse-frontend`); backend agents must keep placeholders unchanged.

## Conventions

1. Test contracts live in [src-tauri/tests/fixtures/](src-tauri/tests/fixtures/) (fake names and numbers only): each PDF is an export of the DOCX of the same name, and the tests check both give the same text. `*-photo.jpg` are tilted, noisy pictures of them for the OCR tests (the French one is stored sideways with an EXIF note), `contract-ar-small.png` is screenshot-sized, `contract-ar-curved.jpg` is folded, curved paper, and `contract-mixed.pdf` is a digital French page followed by a scanned Arabic one. `cargo test --manifest-path src-tauri/Cargo.toml print_files -- --ignored --nocapture` prints what the app reads in each, or in the files named in `JURI_PRINT="a.pdf:b.png"`.
2. Contracts are in Arabic and French (sometimes both); test every text feature with both, including RTL display.
3. The look is shared with the web and mobile apps: [src/theme.css](src/theme.css) copies the web tokens (`../contralyse-frontend/src/index.css`) under the same names, plus buttons, cards and the zellij background; [src/App.css](src/App.css) holds the screens. Use the tokens, never raw colors (`--warning-strong` exists only here). No Tailwind. Fonts (Cairo, EB Garamond, JetBrains Mono) and Lucide icons are bundled from npm, never loaded from the internet. The background stays still, so it costs nothing while a contract is read.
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
