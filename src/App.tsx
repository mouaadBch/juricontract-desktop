import { useState } from "react";
import logo from "./assets/logo.png";
import { ExtractedText } from "./components/ExtractedText";
import { FileDrop } from "./components/FileDrop";
import { ReadingProgress } from "./components/ReadingProgress";
import { SelectedFiles } from "./components/SelectedFiles";
import { extractText, forgetPhotos, type Extraction, type Progress } from "./lib/extraction";
import { errorMessage, selectFiles, type FileInfo, type SelectionError } from "./lib/fileInfo";
import "./App.css";

function App() {
  const [files, setFiles] = useState<FileInfo[]>([]);
  const [error, setError] = useState<SelectionError | null>(null);
  const [checking, setChecking] = useState(false);
  const [extraction, setExtraction] = useState<Extraction | null>(null);
  const [reading, setReading] = useState(false);
  const [progress, setProgress] = useState<Progress | null>(null);

  /** Any change to the selection makes the text shown out of date. */
  function changeFiles(next: FileInfo[]) {
    setFiles(next);
    setExtraction(null);
    forgetPhotos();
  }

  async function addPaths(paths: string[]) {
    setError(null);
    setChecking(true);
    try {
      changeFiles(await selectFiles(files, paths));
    } catch (refused) {
      // The current selection stays as it was.
      setError(refused as SelectionError);
    } finally {
      setChecking(false);
    }
  }

  async function readText() {
    setError(null);
    setProgress(null);
    setReading(true);
    try {
      setExtraction(await extractText(files, setProgress));
    } catch (refused) {
      setError(refused as SelectionError);
    } finally {
      setReading(false);
    }
  }

  return (
    <main className={extraction?.pages.some((p) => p.photo) ? "app is-wide" : "app"}>
      <header className="app-header">
        <img src={logo} className="app-logo" alt="" />
        <h1>JuriContrat</h1>
      </header>

      <FileDrop onPaths={addPaths} disabled={checking || reading} />

      {error && (
        <p className="message-error" role="alert" dir="auto">
          {errorMessage(error)}
        </p>
      )}

      {files.length > 0 && (
        <>
          <SelectedFiles files={files} onChange={changeFiles} onError={setError} disabled={reading} />
          {!extraction && !reading && (
            <button type="button" className="button-primary button-wide" onClick={readText}>
              Lire le texte
            </button>
          )}
          {reading && <ReadingProgress files={files} progress={progress} />}
        </>
      )}

      {extraction && <ExtractedText extraction={extraction} files={files} />}
    </main>
  );
}

export default App;
