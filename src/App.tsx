import { CircleAlert, ShieldCheck } from "lucide-react";
import { useState } from "react";
import logo from "./assets/logo.png";
import { ExtractedText } from "./components/ExtractedText";
import { FileDrop } from "./components/FileDrop";
import { LiveReading } from "./components/LiveReading";
import { SelectedFiles } from "./components/SelectedFiles";
import { ThemeButton } from "./components/ThemeButton";
import { extractText, follow, forgetContract, type Extraction, type LivePage } from "./lib/extraction";
import { errorMessage, selectFiles, type FileInfo, type SelectionError } from "./lib/fileInfo";
import { maskText } from "./lib/masking";

function App() {
  const [files, setFiles] = useState<FileInfo[]>([]);
  const [error, setError] = useState<SelectionError | null>(null);
  const [checking, setChecking] = useState(false);
  const [extraction, setExtraction] = useState<Extraction | null>(null);
  /** The pages with placeholders, or null until they are ready. */
  const [masked, setMasked] = useState<string[] | null>(null);
  /** From the click on "Lire le texte" until the text is masked. */
  const [reading, setReading] = useState(false);
  /** Null until the first message, and for stored text (DOCX, digital PDF), which sends none. */
  const [live, setLive] = useState<LivePage | null>(null);

  /** Any change to the selection makes the text shown out of date. */
  function changeFiles(next: FileInfo[]) {
    setFiles(next);
    setExtraction(null);
    setMasked(null);
    forgetContract();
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
    setLive(null);
    setReading(true);
    try {
      const read = await extractText(files, (progress) => setLive((now) => follow(now, progress)));
      setExtraction(read);
      setMasked(await maskText(read));
    } catch (refused) {
      setError(refused as SelectionError);
    } finally {
      setReading(false);
    }
  }

  return (
    <>
      <div className="backdrop" aria-hidden="true" />
      <header className="app-header">
        <img src={logo} className="app-logo" alt="" />
        <span className="app-name">JuriContrat</span>
        <span className="offline" title="Vos fichiers ne quittent pas cet ordinateur.">
          <ShieldCheck className="icon" size={16} aria-hidden="true" />
          Hors ligne
        </span>
        <ThemeButton />
      </header>

      <main className={(reading && live) || extraction?.pages.some((p) => p.photo) ? "app is-wide" : "app"}>
        {files.length === 0 && (
          <div className="intro">
            <h1>Votre contrat reste sur cet ordinateur</h1>
            <p>Il est lu ici, sans internet : rien n'est envoyé.</p>
          </div>
        )}

        <FileDrop onPaths={addPaths} disabled={checking || reading} compact={files.length > 0} />

        {error && (
          <p className="message-error" role="alert">
            <CircleAlert className="icon" size={18} aria-hidden="true" />
            <span dir="auto">{errorMessage(error)}</span>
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
            {reading && !extraction && <LiveReading files={files} live={live} />}
          </>
        )}

        {extraction && (
          <ExtractedText
            extraction={extraction}
            masked={masked}
            onMasked={setMasked}
            masking={reading}
            files={files}
          />
        )}
      </main>
    </>
  );
}

export default App;
