import { DRAWING_TOOL_BY_ID, type DrawingTool } from "@/lib/drawing-tools";
import { drawingThemeVariables } from "@/lib/drawing-themes";
import { Eye, Keyboard, Redo2, Scissors, Settings, Trash2, Undo2 } from "lucide-react";
import { useState, type ComponentType } from "react";

// Same layout as the Windows circular menu: outer radius 78, inner ring 0.22–0.61, outer ring 0.61–1.
const R = 78;
const CENTER_R = R * 0.22;
const MIDDLE_R = R * 0.61;
const PI = Math.PI;

const polar = (radius: number, angle: number) => [Math.cos(angle) * radius, Math.sin(angle) * radius];

/** One ring sector (annular wedge) around the origin, angles in radians. */
const sector = (inner: number, outer: number, from: number, to: number) => {
  const [x0, y0] = polar(outer, from);
  const [x1, y1] = polar(outer, to);
  const [x2, y2] = polar(inner, to);
  const [x3, y3] = polar(inner, from);
  return `M${x0},${y0} A${outer},${outer} 0 0 1 ${x1},${y1} L${x2},${y2} A${inner},${inner} 0 0 0 ${x3},${y3} Z`;
};

type Slot = { key: string; slot: number; tool?: DrawingTool; action?: "clear" | "snip" };
const SLOTS: Slot[] = [
  { key: "pen", slot: 0, tool: "pen" },
  { key: "arrow", slot: 1, tool: "arrow" },
  { key: "number", slot: 2, tool: "number" },
  { key: "eraser", slot: 3, tool: "eraser" },
  { key: "rectangle", slot: 4, tool: "rectangle" },
  { key: "ellipse", slot: 5, tool: "ellipse" },
  { key: "check-mark", slot: 6, tool: "check-mark" },
  { key: "cross-mark", slot: 7, tool: "cross-mark" },
  { key: "text", slot: 8, tool: "text" },
  { key: "line", slot: 9, tool: "line" },
  { key: "select", slot: 10, tool: "select" },
  { key: "pointer", slot: 11, tool: "pointer" },
  { key: "clear", slot: 12, action: "clear" },
  { key: "snip", slot: 20, action: "snip" },
  { key: "mosaic", slot: 21, tool: "mosaic" },
];

/** Start angle and sweep of a slot (the Windows radial_sector table). */
const slotAngles = (slot: number): [number, number] => {
  switch (slot) {
    case 8: return [0, PI / 6];
    case 20: return [PI / 6, PI / 6];
    case 10: return [(PI * 2) / 3, PI / 6];
    case 21: return [(PI * 5) / 6, PI / 6];
    case 9: return [PI / 3, PI / 6];
    case 12: return [PI / 2, PI / 6];
    default: return [(slot % 6) * (PI / 3) - (PI * 2) / 3, PI / 3];
  }
};

type Props = {
  /** Where the menu opens (window pixels). */
  x: number;
  y: number;
  tools: DrawingTool[];
  colors: [string, string];
  style: string;
  activeTool: string;
  canUndo: boolean;
  canRedo: boolean;
  onTool: (tool: DrawingTool) => void;
  onColor: (color: string) => void;
  onClear: () => void;
  onSnip: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onToggleToolbar: () => void;
  onToggleKeys: () => void;
  onSettings: () => void;
  onClose: () => void;
};

export function RadialMenu({
  x, y, tools, colors, style, activeTool, canUndo, canRedo,
  onTool, onColor, onClear, onSnip, onUndo, onRedo, onToggleToolbar, onToggleKeys, onSettings, onClose,
}: Props) {
  const [hover, setHover] = useState<string | null>(null);
  const cx = Math.min(Math.max(x, R + 4), Math.max(R + 4, window.innerWidth - R - 4));
  const cy = Math.min(Math.max(y, R + 4), Math.max(R + 4, window.innerHeight - R - 4));
  const slots = SLOTS.map((entry) => {
    const [start, sweep] = slotAngles(entry.slot);
    const outer = entry.slot >= 6;
    const [lo, hi] = outer ? [MIDDLE_R, R] : [CENTER_R, MIDDLE_R];
    const [ix, iy] = polar((lo + hi) / 2, start + sweep / 2);
    const enabled = entry.action ? true : tools.includes(entry.tool as DrawingTool);
    return { ...entry, path: sector(lo, hi, start, start + sweep), ix, iy, enabled };
  });
  const iconFor = (entry: Slot): ComponentType => {
    if (entry.action === "clear") return Trash2;
    if (entry.action === "snip") return Scissors;
    return DRAWING_TOOL_BY_ID[entry.tool as DrawingTool].icon;
  };
  const run = (entry: Slot) => {
    if (entry.action === "clear") onClear();
    else if (entry.action === "snip") onSnip();
    else if (entry.tool) onTool(entry.tool);
  };

  // The side panel: colors, undo / redo, toolbar + key display, settings.
  const size = Math.max(20, Math.round(R * 0.34));
  const gap = 3;
  const offset = Math.round(R * 0.75);
  const panelW = size * 2 + gap;
  const panelH = size * 4 + gap * 3;
  let px = cx + offset + panelW <= window.innerWidth ? cx + offset : cx - offset - panelW;
  let py = cy + offset + panelH <= window.innerHeight ? cy + offset : cy - offset - panelH;
  px = Math.min(Math.max(px, 0), Math.max(0, window.innerWidth - panelW));
  py = Math.min(Math.max(py, 0), Math.max(0, window.innerHeight - panelH));

  return (
    <div className="radial-backdrop" style={drawingThemeVariables(style)} onPointerDown={onClose} onContextMenu={(event) => { event.preventDefault(); onClose(); }}>
      <div className="radial-menu" style={{ left: cx - R, top: cy - R, width: R * 2, height: R * 2 }}
        onPointerDown={(event) => event.stopPropagation()} onContextMenu={(event) => event.preventDefault()}>
        <svg viewBox={`${-R} ${-R} ${R * 2} ${R * 2}`} width={R * 2} height={R * 2}>
          {slots.map((entry) => (
            <path
              key={entry.key}
              d={entry.path}
              className={`radial-sector ${activeTool === entry.tool ? "active" : ""} ${hover === entry.key ? "hover" : ""} ${entry.enabled ? "" : "disabled"}`}
              onPointerEnter={() => entry.enabled && setHover(entry.key)}
              onPointerLeave={() => setHover(null)}
              onClick={() => entry.enabled && run(entry)}
            />
          ))}
          <circle r={CENTER_R} className="radial-center" onClick={onClose} />
        </svg>
        {slots.map((entry) => {
          const Icon = iconFor(entry);
          return (
            <span key={entry.key} className={`radial-icon ${activeTool === entry.tool ? "active" : ""} ${entry.enabled ? "" : "disabled"}`} style={{ left: R + entry.ix, top: R + entry.iy }}>
              <Icon />
            </span>
          );
        })}
      </div>
      <div
        className="radial-panel"
        style={{ left: px, top: py, width: panelW, gridTemplateColumns: `${size}px ${size}px`, gridAutoRows: `${size}px`, gap }}
        onPointerDown={(event) => event.stopPropagation()}
        onContextMenu={(event) => event.preventDefault()}
      >
        {colors.map((color, index) => (
          <button key={color + index} type="button" className="radial-panel-color" style={{ background: color }} aria-label={color} onClick={() => onColor(color)} />
        ))}
        <button type="button" disabled={!canUndo} onClick={onUndo}><Undo2 /></button>
        <button type="button" disabled={!canRedo} onClick={onRedo}><Redo2 /></button>
        <button type="button" onClick={onToggleToolbar}><Eye /></button>
        <button type="button" onClick={onToggleKeys}><Keyboard /></button>
        <button type="button" className="radial-panel-wide" onClick={onSettings}><Settings /></button>
      </div>
    </div>
  );
}
