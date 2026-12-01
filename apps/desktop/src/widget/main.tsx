import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Widget } from "./Widget";
import "./widget.css";

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element #root not found in widget.html");
}

createRoot(root).render(
  <StrictMode>
    <Widget />
  </StrictMode>,
);
