import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { createLiveSource } from "./data/live/liveSource";
import "./index.css";
import { isDesktopRuntime } from "./lib/settings";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found in index.html");
}

// Inside the desktop app, activity comes from the event engine. A plain browser (`pnpm dev`)
// has no backend, so it gets the preview app; the mock module is only loaded there.
const app = isDesktopRuntime() ? (
  <App source={createLiveSource()} />
) : (
  await import("./mocks/PreviewApp").then(({ PreviewApp }) => <PreviewApp />)
);

createRoot(root).render(<StrictMode>{app}</StrictMode>);
