import "@fontsource-variable/inter";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { DataProvider } from "../data/DataProvider";
import { createLiveSource } from "../data/live/liveSource";
import type { DataSource } from "../data/source";
import { isDesktopRuntime } from "../lib/settings";
import { Widget } from "./Widget";
import "./widget.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found in widget.html");
}

// Inside the desktop app, activity comes from the event engine; a plain browser has no
// backend and shows preview data (the mock module is only loaded there).
const source: DataSource = isDesktopRuntime()
  ? createLiveSource()
  : await import("../mocks/mockSource").then(({ createMockSource }) => createMockSource("live"));

createRoot(root).render(
  <StrictMode>
    <DataProvider source={source}>
      <Widget />
    </DataProvider>
  </StrictMode>,
);
