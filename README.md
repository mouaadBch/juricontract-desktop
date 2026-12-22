# JuriContrat Desktop

Desktop app for JuriContrat, built with Tauri 2 + React + TypeScript (Vite).

- `npm run fetch:pdfium` — once per machine: download the PDF engine (pdfium) the app ships with.
- `npm run tauri dev` — run the app in development.
- `npm run tauri build` — build installers into `src-tauri/target/release/bundle/`.
- `npx tauri icon app-icon.png` — regenerate every icon size from `app-icon.png` (1024×1024), then delete the `android/` and `ios/` folders it creates in `src-tauri/icons/`.
