import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

interface Hint { id: number; text: string; ms: number }

/** The how-to bubble beside the drawing toolbar (a small window of its own, see `tool_hint.rs`). */
export default function ToolHintPage() {
  const [hint, setHint] = useState<Hint | null>(null);
  const bubble = useRef<HTMLDivElement>(null);

  useEffect(() => {
    document.documentElement.classList.add("tool-hint-page");
    if (/Mac/i.test(navigator.userAgent)) document.documentElement.classList.add("tool-hint-rounded");
    const newest = (next: Hint | null) => {
      if (next) setHint((current) => (current && current.id > next.id ? current : next));
    };
    const listener = listen<Hint>("tool-hint", (event) => newest(event.payload));
    // Ask only once the listener is in place, so a hint sent while the page loaded is not lost.
    void listener.then(() => invoke<Hint | null>("tool_hint_current")).then(newest).catch(console.error);
    return () => void listener.then((unlisten) => unlisten());
  }, []);

  useLayoutEffect(() => {
    if (!hint || !bubble.current) return;
    const { width, height } = bubble.current.getBoundingClientRect();
    void invoke("tool_hint_place", { id: hint.id, width, height }).catch(console.error);
  }, [hint]);

  return hint && (
    <div ref={bubble} className="tool-hint-bubble" role="status" onPointerDown={() => void invoke("tool_hint_hide")}>
      {hint.text}
    </div>
  );
}
