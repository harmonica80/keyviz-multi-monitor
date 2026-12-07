import { alignmentForColumn, alignmentForRow, type Alignment } from "@/types/style";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState, type CSSProperties } from "react";

type KeyItem = { label: string; modifier: boolean; mouseKind: string | null; pressed: boolean };
type KeyVisual = {
  visible: boolean;
  groups: { keys: KeyItem[] }[];
  flexDirection: string;
  alignment: string;
  marginX: number;
  marginY: number;
  style: string;
  textSize: number;
  backgroundEnabled: boolean;
  backgroundColor: string;
};

type Theme = { key: string; text: string; border: string; borderWidth: number; shadow: string | null; shadowY: number; pressedY: number };

const raised = (key: string, text: string, shadow: string): Theme => ({ key, text, border: shadow, borderWidth: 1, shadow, shadowY: 6, pressedY: 4 });
const themeOf = (style: string): Theme => {
  switch (style) {
    case "outline": return { key: "#ffffff", text: "#24272b", border: "#30343a", borderWidth: 2, shadow: null, shadowY: 0, pressedY: 2 };
    case "raised": return raised("#f7f9fb", "#24272b", "#cfd5dc");
    case "dark": return raised("#202838", "#ffffff", "#0e1420");
    case "retro": return raised("#f6e8b8", "#3b3423", "#bd984b");
    case "mint": return raised("#edfff9", "#103f37", "#4bc8a8");
    case "rose": return raised("#fff2f5", "#53222f", "#ef86a1");
    default: return { key: "#ffffff", text: "#202124", border: "#e2e7ee", borderWidth: 1, shadow: "#e0e2e6", shadowY: 3, pressedY: 2 };
  }
};

const MouseIcon = ({ kind, size, color }: { kind: string; size: number; color: string }) => {
  const lower = kind.toLowerCase();
  const left = lower.includes("left");
  const right = lower.includes("right");
  const wheel = !left && !right;
  return (
    <svg width={size} height={size * 1.25} viewBox="0 0 24 30" fill="none" stroke={color} strokeWidth="2">
      <rect x="3" y="2" width="18" height="26" rx="9" />
      <path d="M12 2v11M3 13h18" />
      {left && <path d="M12 2H12A9 9 0 0 0 3 11v2h9Z" fill={color} />}
      {right && <path d="M12 2A9 9 0 0 1 21 11v2h-9Z" fill={color} />}
      {wheel && <rect x="10" y="5" width="4" height="7" rx="2" fill={color} />}
    </svg>
  );
};

const transparentPage = () => {
  document.documentElement.style.background = "transparent";
  document.body.style.background = "transparent";
  document.body.style.margin = "0";
  document.body.style.overflow = "hidden";
};

/** The key display: every key group as a row of key caps, laid out like the Windows overlay. */
export function MacKeysPage() {
  const [visual, setVisual] = useState<KeyVisual | null>(null);
  useEffect(() => {
    transparentPage();
    void invoke<KeyVisual | null>("mac_overlay_key_state").then((state) => state && setVisual(state)).catch(console.error);
    const unlisten = listen<KeyVisual>("mac-key-visual", (event) => setVisual(event.payload));
    return () => void unlisten.then((fn) => fn());
  }, []);
  if (!visual || !visual.visible || visual.groups.length === 0) return null;
  const size = Math.max(8, visual.textSize || 24);
  const theme = themeOf(visual.style);
  const column = visual.flexDirection.startsWith("column");
  const align = (column ? alignmentForColumn : alignmentForRow)[(visual.alignment as Alignment) in alignmentForRow ? (visual.alignment as Alignment) : "bottom-center"];
  const keyHeight = Math.round(size * 1.9);
  const container: CSSProperties = {
    position: "fixed",
    inset: 0,
    boxSizing: "border-box",
    padding: `${visual.marginY}px ${visual.marginX}px`,
    display: "flex",
    flexDirection: visual.flexDirection as CSSProperties["flexDirection"],
    gap: Math.round(size * 0.5),
    fontFamily: '"SF Pro Text", "PingFang TC", "Microsoft JhengHei", system-ui, sans-serif',
    ...align,
  };
  return (
    <div style={container}>
      {visual.groups.map((group, groupIndex) => (
        <div
          key={groupIndex}
          style={{
            display: "flex",
            alignItems: "center",
            gap: Math.round(size * 0.3),
            padding: visual.backgroundEnabled ? Math.round(size * 0.35) : 0,
            borderRadius: Math.round(size * 0.5),
            background: visual.backgroundEnabled ? visual.backgroundColor : "transparent",
          }}
        >
          {group.keys.map((key, keyIndex) => (
            <div key={keyIndex} style={{ display: "flex", alignItems: "center", gap: Math.round(size * 0.3) }}>
              {keyIndex > 0 && <span style={{ color: theme.text === "#ffffff" ? "#ffffff" : "#444", fontSize: size * 0.7, opacity: 0.8 }}>+</span>}
              <div
                style={{
                  boxSizing: "border-box",
                  minWidth: keyHeight,
                  height: keyHeight,
                  padding: `0 ${Math.round(size * 0.6)}px`,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  borderRadius: Math.round(size * 0.35),
                  background: theme.key,
                  color: theme.text,
                  border: `${theme.borderWidth}px solid ${theme.border}`,
                  boxShadow: theme.shadow ? `0 ${key.pressed ? Math.max(1, theme.shadowY - theme.pressedY) : theme.shadowY}px 0 ${theme.shadow}` : "none",
                  transform: `translateY(${key.pressed ? theme.pressedY : 0}px)`,
                  fontSize: size,
                  fontWeight: key.modifier ? 600 : 500,
                  whiteSpace: "nowrap",
                }}
              >
                {key.mouseKind ? <MouseIcon kind={key.mouseKind} size={size} color={theme.text} /> : key.label}
              </div>
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

type CursorStyle = { size: number; color: string; opacity: number; thickness: number };

/** The cursor highlight: a ring that fills this (cursor-sized, moving) window. */
export function MacCursorPage() {
  const [style, setStyle] = useState<CursorStyle>({ size: 80, color: "#ff0000", opacity: 50, thickness: 6 });
  useEffect(() => {
    transparentPage();
    void invoke<CursorStyle | null>("mac_overlay_cursor_state").then((state) => state && setStyle(state)).catch(console.error);
    const unlisten = listen<CursorStyle>("mac-cursor-style", (event) => setStyle(event.payload));
    return () => void unlisten.then((fn) => fn());
  }, []);
  const opacity = style.opacity > 1 ? style.opacity / 100 : style.opacity;
  return (
    <div
      style={{
        position: "fixed",
        left: 4,
        top: 4,
        right: 4,
        bottom: 4,
        boxSizing: "border-box",
        borderRadius: "50%",
        border: `${Math.max(1, style.thickness)}px solid ${style.color}`,
        opacity,
      }}
    />
  );
}
