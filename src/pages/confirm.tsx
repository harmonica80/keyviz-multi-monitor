import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

/** Small confirmation window (message, optional "don't show again" checkbox, two buttons). */

type Request = { title: string; message: string; checkbox: string | null; okLabel: string; cancelLabel: string };

export default function ConfirmPage() {
  const id = Number(new URLSearchParams(window.location.search).get("id") ?? "0");
  const [request, setRequest] = useState<Request | null>(null);
  const [checked, setChecked] = useState(false);

  useEffect(() => {
    invoke<Request>("confirm_dialog_info", { id })
      .then(setRequest)
      .catch(console.error);
  }, [id]);

  const answer = (ok: boolean) => void invoke("confirm_dialog_answer", { id, ok, checked });

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") answer(false);
      else if (event.key === "Enter") answer(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [checked]);

  if (!request) return null;
  return (
    <div className="confirm-root">
      <style>{`
        html, body, #root { margin: 0; width: 100%; height: 100%; overflow: hidden; background: #fff; }
        .confirm-root { box-sizing: border-box; height: 100%; padding: 18px 20px 14px; display: flex; flex-direction: column; font: 14px/1.5 "Segoe UI", "Microsoft JhengHei", sans-serif; color: #222; user-select: none; }
        .confirm-message { flex: 1; white-space: pre-wrap; word-break: break-all; overflow: auto; }
        .confirm-check { display: flex; align-items: center; gap: 8px; margin: 10px 0 12px; cursor: pointer; }
        .confirm-buttons { display: flex; justify-content: flex-end; gap: 8px; }
        .confirm-buttons button { min-width: 88px; padding: 6px 14px; border-radius: 6px; border: 1px solid #c9c9c9; background: #f4f4f4; cursor: pointer; font: inherit; }
        .confirm-buttons button.primary { background: #2b7cff; border-color: #2b7cff; color: #fff; }
      `}</style>
      <div className="confirm-message">{request.message}</div>
      {request.checkbox && (
        <label className="confirm-check">
          <input type="checkbox" checked={checked} onChange={(event) => setChecked(event.target.checked)} />
          {request.checkbox}
        </label>
      )}
      <div className="confirm-buttons">
        <button className="primary" autoFocus onClick={() => answer(true)}>{request.okLabel}</button>
        <button onClick={() => answer(false)}>{request.cancelLabel}</button>
      </div>
    </div>
  );
}
