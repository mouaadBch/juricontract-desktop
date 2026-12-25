import { FileText, House, ShieldCheck, Users } from "lucide-react";
import { useCallback, useRef, useState } from "react";
import { ThemeButton } from "./components/ThemeButton";
import { type Client, listClients } from "./lib/clients";
import { useFileDrop } from "./lib/useFileDrop";
import { ClientsScreen } from "./screens/ClientsScreen";
import { type ContractHandle, ContractScreen } from "./screens/ContractScreen";
import { HomeScreen } from "./screens/HomeScreen";

const SCREENS = [
  { key: "home", name: "Accueil", icon: House },
  { key: "contract", name: "Contrat", icon: FileText },
  { key: "clients", name: "Clients", icon: Users },
] as const;

type ScreenKey = (typeof SCREENS)[number]["key"];

function App() {
  const [screen, setScreen] = useState<ScreenKey>("home");
  /** Kept here: the Clients screen is taken away when another one is shown. */
  const [client, setClient] = useState<Client | null>(null);
  /** A contract is open, or being opened. */
  const [hasContract, setHasContract] = useState(false);
  /** Why the last files or contract could not be opened, for the home screen. */
  const [refused, setRefused] = useState<string | null>(null);
  const contract = useRef<ContractHandle>(null);

  const showContract = useCallback(() => {
    setRefused(null);
    setScreen("contract");
  }, []);

  const contractChanged = useCallback((open: boolean) => {
    setHasContract(open);
    if (!open) setScreen((now) => (now === "contract" ? "home" : now));
  }, []);

  /** Starts a new contract, on its own screen once its files are accepted. */
  async function start(paths: string[], forClient: Client | null = null) {
    if (paths.length === 0) return null;
    return (await contract.current?.start(paths, forClient)) ?? null;
  }

  const startFromHome = async (paths: string[]) => setRefused(await start(paths));

  const dragging = useFileDrop((paths) => {
    if (screen === "home") startFromHome(paths);
    else if (screen === "contract") contract.current?.add(paths);
  });

  function open(id: number) {
    showContract();
    contract.current?.open(id);
  }

  /** From the contract on screen, back to its client. */
  async function showClient(id: number) {
    const clients = await listClients("").catch(() => []);
    setClient(clients.find((client) => client.id === id) ?? null);
    setScreen("clients");
  }

  return (
    <div className="shell">
      <nav className="rail" aria-label="Écrans">
        <span className="app-logo" role="img" aria-label="JuriContrat" />
        {SCREENS.map(({ key, name, icon: Icon }) => (
          <button
            key={key}
            type="button"
            aria-current={key === screen ? "page" : undefined}
            disabled={key === "contract" && !hasContract}
            title={key === "contract" && !hasContract ? "Aucun contrat ouvert" : undefined}
            onClick={() => setScreen(key)}
          >
            <Icon className="icon" size={22} aria-hidden="true" />
            {name}
          </button>
        ))}
        <span className="offline" title="Vos fichiers ne quittent pas cet ordinateur.">
          <ShieldCheck className="icon" size={22} aria-hidden="true" />
          Hors ligne
        </span>
        <ThemeButton />
      </nav>

      {screen === "home" && (
        <HomeScreen
          dragging={dragging}
          error={refused}
          onPaths={startFromHome}
          onOpen={open}
          onClients={() => setScreen("clients")}
        />
      )}
      {/* Hidden, never taken away: the contract being read or corrected must still be there on the way
          back. Not React's <Activity>: it restarts effects, and useReview would drop the corrections. */}
      <div className="screen" hidden={screen !== "contract"}>
        <ContractScreen
          ref={contract}
          shown={screen === "contract"}
          dragging={dragging && screen === "contract"}
          onShow={showContract}
          onChanged={contractChanged}
          onNotOpened={setRefused}
          onBack={(clientId) => (clientId === null ? setScreen("home") : showClient(clientId))}
        />
      </div>
      {screen === "clients" && (
        <ClientsScreen chosen={client} onChoose={setClient} onOpen={open} onNew={start} opened={contract} />
      )}
    </div>
  );
}

export default App;
