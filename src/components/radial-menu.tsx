import { DRAWING_TOOL_BY_ID, type DrawingTool } from "@/lib/drawing-tools";
import { drawingThemeVariables } from "@/lib/drawing-themes";
import { useState } from "react";

// Same size as the Windows circular menu (outer radius 78).
const OUTER = 78;
const MIDDLE = 52;
const INNER = 28;

const polar = (radius: number, angle: number) => [Math.cos(angle) * radius, Math.sin(angle) * radius];

/** One ring sector (annular wedge) around the origin, angles in radians. */
const sector = (inner: number, outer: number, from: number, to: number) => {
  const [x0, y0] = polar(outer, from);
  const [x1, y1] = polar(outer, to);
  const [x2, y2] = polar(inner, to);
  const [x3, y3] = polar(inner, from);
  return `M${x0},${y0} A${outer},${outer} 0 0 1 ${x1},${y1} L${x2},${y2} A${inner},${inner} 0 0 0 ${x3},${y3} Z`;
};

type Props = {
  /** Where the menu opens (window pixels). */
  x: number;
  y: number;
  tools: DrawingTool[];
  colors: [string, string];
  style: string;
  activeTool: string;
  onTool: (tool: DrawingTool) => void;
  onColor: (color: string) => void;
  onClose: () => void;
};

/** The circular menu: inner ring + outer ring of six tools each, two quick colors in the center. */
export function RadialMenu({ x, y, tools, colors, style, activeTool, onTool, onColor, onClose }: Props) {
  const [hover, setHover] = useState<string | null>(null);
  const ordered = [...tools.filter((tool) => tool !== "pointer"), ...(tools.includes("pointer") ? ["pointer" as DrawingTool] : [])];
  const cx = Math.min(Math.max(x, OUTER + 4), Math.max(OUTER + 4, window.innerWidth - OUTER - 4));
  const cy = Math.min(Math.max(y, OUTER + 4), Math.max(OUTER + 4, window.innerHeight - OUTER - 4));
  const slots = ordered.slice(0, 12).map((tool, index) => {
    const outer = index >= 6;
    const slot = index % 6;
    const start = -Math.PI / 2 - Math.PI / 6 + (slot * Math.PI) / 3;
    const end = start + Math.PI / 3;
    const [lo, hi] = outer ? [MIDDLE, OUTER] : [INNER, MIDDLE];
    const [ix, iy] = polar((lo + hi) / 2, (start + end) / 2);
    return { tool, path: sector(lo + 1, hi, start + 0.012, end - 0.012), ix, iy };
  });
  return (
    <div className="radial-backdrop" style={drawingThemeVariables(style)} onPointerDown={onClose} onContextMenu={(event) => { event.preventDefault(); onClose(); }}>
      <div className="radial-menu" style={{ left: cx - OUTER, top: cy - OUTER, width: OUTER * 2, height: OUTER * 2 }}
        onPointerDown={(event) => event.stopPropagation()} onContextMenu={(event) => event.preventDefault()}>
        <svg viewBox={`${-OUTER} ${-OUTER} ${OUTER * 2} ${OUTER * 2}`} width={OUTER * 2} height={OUTER * 2}>
          {slots.map(({ tool, path }) => (
            <path
              key={tool}
              d={path}
              className={`radial-sector ${activeTool === tool ? "active" : ""} ${hover === tool ? "hover" : ""}`}
              onPointerEnter={() => setHover(tool)}
              onPointerLeave={() => setHover(null)}
              onClick={() => onTool(tool)}
            />
          ))}
          <circle r={INNER - 2} className="radial-center" onClick={onClose} />
        </svg>
        {slots.map(({ tool, ix, iy }) => {
          const Icon = DRAWING_TOOL_BY_ID[tool].icon;
          return (
            <span key={tool} className={`radial-icon ${activeTool === tool ? "active" : ""}`} style={{ left: OUTER + ix, top: OUTER + iy }}>
              <Icon />
            </span>
          );
        })}
        {colors.map((color, index) => (
          <button
            key={color + index}
            className="radial-color"
            style={{ left: OUTER + (index === 0 ? -10 : 10), top: OUTER, background: color }}
            aria-label={color}
            onClick={() => onColor(color)}
          />
        ))}
      </div>
    </div>
  );
}
