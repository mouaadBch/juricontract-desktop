import logo from "./assets/logo.png";
import "./App.css";

function App() {
  return (
    <main className="welcome">
      <img src={logo} className="welcome-logo" alt="JuriContrat" />
      <h1>JuriContrat</h1>
      <p>Analyse et rédaction de contrats selon le droit marocain</p>
    </main>
  );
}

export default App;
