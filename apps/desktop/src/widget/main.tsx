import "@fontsource-variable/inter";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { DataProvider } from "../data/DataProvider";
// Activity uses the preview source until the event engine (Phase 2) is connected.
import { createMockSource } from "../mocks/mockSource";
import { Widget } from "./Widget";
import "./widget.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found in widget.html");
}

const source = createMockSource("live");

createRoot(root).render(
  <StrictMode>
    <DataProvider source={source}>
      <Widget />
    </DataProvider>
  </StrictMode>,
);
