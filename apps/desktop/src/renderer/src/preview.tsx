import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QuickLookWindow } from "./quickLook";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QuickLookWindow />
  </StrictMode>,
);
