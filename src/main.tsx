import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

import { invoke as dbgInvoke } from "@tauri-apps/api/core";
import { getCurrentWindow as dbgWin } from "@tauri-apps/api/window";
const dbg = (text: string) => void dbgInvoke("dbg_log", { text }).catch(() => {});
window.addEventListener("error", (e) => dbg("ERROR " + e.message));
window.addEventListener("unhandledrejection", (e) => dbg("REJECT " + String(e.reason)));
const oldError = console.error; console.error = (...a: unknown[]) => { dbg("CONSOLE " + a.map(String).join(" ")); oldError(...a); };
window.addEventListener("keydown", (e) => dbg(`KEYDOWN ${e.code} target=${(e.target as Element)?.tagName}`), true);
window.addEventListener("focus", () => dbg("FOCUS")); window.addEventListener("blur", () => dbg("BLUR"));
dbg("LOADED " + location.search);
if (location.search.includes("drawing-toolbar")) window.setInterval(async () => {
  const p = await dbgWin().outerPosition(); const s = await dbgWin().scaleFactor();
  const b = document.querySelector(".drawing-hotkey-badge")?.closest("button");
  if (b) { const r = b.getBoundingClientRect(); dbg(`BTN pen ${p.x / s + r.x + r.width / 2} ${p.y / s + r.y + r.height / 2} title=${b.title} html=${document.querySelectorAll(".drawing-hotkey-badge").length}`); }
  else dbg("no badge; buttons=" + document.querySelectorAll("button").length);
}, 3000);
