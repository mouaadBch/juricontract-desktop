import { useCallback, useState } from "react";
import logo from "./assets/logo.png";
import { FileDrop } from "./components/FileDrop";
import { SelectedFiles } from "./components/SelectedFiles";
import { errorMessage, selectFiles, type FileInfo, type SelectionError } from "./lib/fileInfo";
import "./App.css";

function App() {
  const [files, setFiles] = useState<FileInfo[]>([]);
  const [error, setError] = useState<SelectionError | null>(null);
  const [checking, setChecking] = useState(false);

  const handlePaths = useCallback(
    async (paths: string[]) => {
      setError(null);
      setChecking(true);
      try {
        setFiles(await selectFiles(files, paths));
      } catch (refused) {
        // The current selection stays as it was.
        setError(refused as SelectionError);
      } finally {
        setChecking(false);
      }
    },
    [files],
  );

  return (
    <main className="app">
      <header className="app-header">
        <img src={logo} className="app-logo" alt="" />
        <h1>JuriContrat</h1>
      </header>

      <FileDrop onPaths={handlePaths} disabled={checking} />

      {error && (
        <p className="message-error" role="alert" dir="auto">
          {errorMessage(error)}
        </p>
      )}

      {files.length > 0 && <SelectedFiles files={files} onChange={setFiles} onError={setError} />}
    </main>
  );
}

export default App;
