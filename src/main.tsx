import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";

// No telemetry. No analytics. No crash upload. No remote content.
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
