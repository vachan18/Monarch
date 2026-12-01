import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
// Activity uses the preview source until the event engine (Phase 2) is connected.
import { PreviewApp } from "./mocks/PreviewApp";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found in index.html");
}

createRoot(root).render(
  <StrictMode>
    <PreviewApp />
  </StrictMode>,
);
