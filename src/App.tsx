import { useCallback, useState } from "react";
import logo from "./assets/logo.png";
import { ExtractedText } from "./components/ExtractedText";
import { FileDrop } from "./components/FileDrop";
import { SelectedFiles } from "./components/SelectedFiles";
import { extractText, type Extraction } from "./lib/extraction";
import { errorMessage, selectFiles, type FileInfo, type SelectionError } from "./lib/fileInfo";
import "./App.css";

function App() {
  const [files, setFiles] = useState<FileInfo[]>([]);
  const [error, setError] = useState<SelectionError | null>(null);
  const [checking, setChecking] = useState(false);
  const [extraction, setExtraction] = useState<Extraction | null>(null);
  const [reading, setReading] = useState(false);

  /** Any change to the selection makes the text shown out of date. */
  const changeFiles = useCallback((next: FileInfo[]) => {
    setFiles(next);
    setExtraction(null);
  }, []);

  const handlePaths = useCallback(
    async (paths: string[]) => {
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
    },
    [files, changeFiles],
  );

  async function readText() {
    setError(null);
    setReading(true);
    try {
      setExtraction(await extractText(files));
    } catch (refused) {
      setError(refused as SelectionError);
    } finally {
      setReading(false);
    }
  }

  return (
    <main className="app">
      <header className="app-header">
        <img src={logo} className="app-logo" alt="" />
        <h1>JuriContrat</h1>
      </header>

      <FileDrop onPaths={handlePaths} disabled={checking || reading} />

      {error && (
        <p className="message-error" role="alert" dir="auto">
          {errorMessage(error)}
        </p>
      )}

      {files.length > 0 && (
        <>
          <SelectedFiles files={files} onChange={changeFiles} onError={setError} />
          {!extraction && (
            <button type="button" className="button-primary button-wide" onClick={readText} disabled={reading}>
              {reading ? "Lecture…" : "Lire le texte"}
            </button>
          )}
        </>
      )}

      {extraction && <ExtractedText extraction={extraction} />}
    </main>
  );
}

export default App;
