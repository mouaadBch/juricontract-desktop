import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
// The fonts ship inside the app: nothing is downloaded when it runs.
import "@fontsource-variable/cairo";
import "@fontsource-variable/eb-garamond";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-600.css";
import "./theme.css";
import "./App.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
