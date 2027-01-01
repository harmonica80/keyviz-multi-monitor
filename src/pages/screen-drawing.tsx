import { translate, useLocale, useTranslation } from "@/lib/i18n";
import { RadialMenu } from "@/components/radial-menu";
import { DEFAULT_RADIAL_COLORS } from "@/lib/radial-colors";
import { TOOL_HINTS } from "@/lib/tool-hints";
import { hotkeyItemForCode, hotkeyItemForSlot, type HotkeyItem } from "@/lib/tool-hotkeys";
import { DrawingToolbarView, DRAWING_TOOLBAR_COLORS, type PanelSide, type ToolbarOrientation } from "@/components/drawing-toolbar-view";
import { useOverlayProbe } from "@/lib/overlay-probe";
import { keymaps } from "@/lib/keymaps";
import { radialToolbarKeyAction } from "@/lib/radial-shortcut";
import { drawingThemeVariables } from "@/lib/drawing-themes";
import {
  DRAWING_TOOL_BY_ID,
  isDrawingToolItem,
  type DrawingTool,
} from "@/lib/drawing-tools";
import {
  DRAWING_TOOLBAR_STORE,
  TOOLBAR_ICON_SCALE,
  type DrawingToolbarStore,
  useDrawingToolbar,
} from "@/stores/drawing_toolbar";
import { useKeyEvent } from "@/stores/key_event";
import { listenForUpdates } from "@/stores/sync";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { ask, message, open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { availableMonitors, currentMonitor, cursorPosition, getCurrentWindow } from "@tauri-apps/api/window";
import { toolbarLimit } from "@/lib/toolbar-layout";
import {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";

type Point = { x: number; y: number };
type TextEditor = { start: Point; value: string; color: string; width: number };
type Tool = DrawingTool;
/** arrow: 0 single, 1 double, 2 dot at the tail; dash: dashed line; measure: show the length. */
type ShapeStyle = { scale?: number; arrow?: number; dash?: boolean; measure?: boolean; unit?: number; fill?: boolean; source?: { bitmap: ImageBitmap; scale: number } };
type Drawing = (
  | { tool: "pen" | "eraser"; points: Point[]; color: string; width: number }
  | { tool: "line" | "arrow" | "rectangle" | "ellipse" | "check-mark" | "cross-mark" | "mosaic" | "ruler" | "protractor"; start: Point; end: Point; color: string; width: number; style?: ShapeStyle }
  | { tool: "poly"; points: Point[]; color: string; width: number; dash: boolean }
  | { tool: "text"; start: Point; text: string; color: string; width: number; outline?: string | null }
  | { tool: "number"; center: Point; value: number; color: string; width: number; rounded?: boolean; label?: number }
) & { /** Rotation (radians) about the drawing's own center. */ rot?: number; /** Turned frame of a drawing whose points are baked (pen, arrow ...); display only. */ frot?: number };
type DrawingCommand =
  | { type: "tool"; value: Tool }
  | { type: "color"; value: string }
  | { type: "width"; value: number }
  | { type: "clear" }
  | { type: "numberStyle"; rounded: boolean; label: number }
  | { type: "extraStyles"; values: number[] }
  | { type: "textOutline"; value: string | null }
  | { type: "radialConfig"; tools: string[]; rightClick: boolean; style: string; colors: string[] }
  | { type: "radialOpen"; x: number; y: number }
  | { type: "radialClose" }
  | { type: "group" }
  | { type: "deleteSelection" }
  | { type: "deselect" }
  | { type: "collect" }
  | { type: "loadJson"; hasImage: boolean; width: number; height: number; drawings: Drawing[] }
  | { type: "closeOpened" }
  | { type: "zoom"; enabled: boolean; lens?: "circle" | "rounded" }
  | { type: "zoomPointer"; x: number; y: number }
  | { type: "undo" }
  | { type: "redo" };
type ToolChangedPayload = { tool: Tool };
/** `color`: shared color of the selected objects (null when mixed or nothing is selected). */
type DrawingSelectionPayload = { count: number; grouped: boolean; color?: string | null };

const COLORS = DRAWING_TOOLBAR_COLORS;
const WIDTHS = [2, 5, 9, 15];
const MIN_WIDTH = 1;
const MAX_WIDTH = WIDTHS[WIDTHS.length - 1];

const keyboardEventKey = (event: KeyboardEvent): string => {
  if (event.code.startsWith("Key")) return event.code;
  if (event.code.startsWith("Digit")) return `Num${event.code.slice(5)}`;
  if (event.code.startsWith("Numpad")) return `Kp${event.code.slice(6)}`;
  return event.key.length === 1 ? event.key : event.key;
};

const shortcutMatchesEvent = (event: KeyboardEvent, shortcut: string[]) => {
  if (shortcut.length === 0) return false;
  const mainKey = keyboardEventKey(event);
  return shortcut.every((key) => {
    if (key === "ControlLeft" || key === "ControlRight" || key === "Control") return event.ctrlKey;
    if (key === "ShiftLeft" || key === "ShiftRight" || key === "Shift") return event.shiftKey;
    if (key === "Alt" || key === "AltLeft" || key === "AltRight") return event.altKey;
    if (key === "MetaLeft" || key === "MetaRight" || key === "Meta") return event.metaKey;
    return key === mainKey || (key.startsWith("Num") && mainKey === `Kp${key.slice(3)}`);
  });
};

const formatShortcut = (shortcut: string[]) =>
  shortcut.map((key) => keymaps[key]?.label ?? key).join(" + ");

const drawTaperedArrow = (
  context: CanvasRenderingContext2D,
  start: Point,
  end: Point,
  width: number,
) => {
  const dx = end.x - start.x;
  const dy = end.y - start.y;
  const distance = Math.hypot(dx, dy);
  if (distance < 2) return;
  const ux = dx / distance;
  const uy = dy / distance;
  const nx = -uy;
  const ny = ux;
  const headLength = Math.min(Math.min(Math.max(26, 24 + width * 0.7), 36), distance * 0.38);
  const headHalf = Math.min(Math.min(Math.max(14, 11 + width * 0.9), 25), distance * 0.2);
  const startHalf = 0.7;
  const shaftHalf = Math.min(Math.max(4, 3 + width * 0.45), 10);
  const point = (along: number, normal: number) => ({
    x: start.x + ux * along + nx * normal,
    y: start.y + uy * along + ny * normal,
  });
  const headBase = distance - headLength;
  const points = [
    point(0, startHalf),
    point(headBase, shaftHalf),
    point(headBase, headHalf),
    end,
    point(headBase, -headHalf),
    point(headBase, -shaftHalf),
    point(0, -startHalf),
  ];
  context.beginPath();
  context.moveTo(points[0].x, points[0].y);
  points.slice(1).forEach((pointValue) => context.lineTo(pointValue.x, pointValue.y));
  context.closePath();
  context.fill();
};

type ShapeDrawing = Extract<Drawing, { start: Point; end: Point }>;

/** Mosaic: the frozen screen picture inside the rectangle, shrunk to blocks and enlarged without smoothing. */
const drawMosaic = (context: CanvasRenderingContext2D, drawing: ShapeDrawing) => {
  const source = drawing.style?.source;
  if (!source) return;
  const x = Math.min(drawing.start.x, drawing.end.x);
  const y = Math.min(drawing.start.y, drawing.end.y);
  const w = Math.abs(drawing.end.x - drawing.start.x);
  const h = Math.abs(drawing.end.y - drawing.start.y);
  if (w < 2 || h < 2) return;
  const block = Math.min(45, Math.max(6, drawing.width * 3));
  const columns = Math.max(1, Math.ceil(w / block));
  const rows = Math.max(1, Math.ceil(h / block));
  const tiny = document.createElement("canvas");
  tiny.width = columns;
  tiny.height = rows;
  const tinyContext = tiny.getContext("2d");
  if (!tinyContext) return;
  tinyContext.imageSmoothingEnabled = true;
  tinyContext.imageSmoothingQuality = "high";
  tinyContext.drawImage(source.bitmap, x * source.scale, y * source.scale, w * source.scale, h * source.scale, 0, 0, columns, rows);
  context.beginPath();
  context.rect(x, y, w, h);
  context.clip();
  context.imageSmoothingEnabled = false;
  context.drawImage(tiny, 0, 0, columns, rows, x, y, columns * block, rows * block);
};

type LensState = { bitmap: ImageBitmap; level: number; shape: "circle" | "rounded"; px: number; py: number; badgeUntil: number };

/** Local magnifier: a circle / rounded rectangle beside the pointer showing the screen snapshot (and the drawings) enlarged. */
const drawLens = (context: CanvasRenderingContext2D, lens: LensState, drawings: Drawing[]) => {
  const screenW = window.innerWidth;
  const screenH = window.innerHeight;
  const height = Math.min(420, Math.max(200, screenH * 0.26));
  const lensW = lens.shape === "circle" ? height * 1.1 : height * 1.5;
  const lensH = lens.shape === "circle" ? height * 1.1 : height;
  const gap = 30;
  let x = lens.px + gap;
  let y = lens.py - lensH - gap;
  if (x + lensW > screenW) x = lens.px - lensW - gap;
  if (y < 0) y = lens.py + gap;
  x = Math.min(Math.max(0, x), Math.max(0, screenW - lensW));
  y = Math.min(Math.max(0, y), Math.max(0, screenH - lensH));
  const outline = () => {
    context.beginPath();
    if (lens.shape === "circle") context.arc(x + lensW / 2, y + lensH / 2, lensW / 2, 0, Math.PI * 2);
    else context.roundRect(x, y, lensW, lensH, Math.max(18, lensH * 0.12));
  };
  context.save();
  context.shadowColor = "rgba(0,0,0,0.22)";
  context.shadowBlur = 14;
  context.shadowOffsetY = 3;
  context.fillStyle = "#ffffff";
  outline();
  context.fill();
  context.restore();
  context.save();
  outline();
  context.clip();
  context.translate(x + lensW / 2, y + lensH / 2);
  context.scale(lens.level, lens.level);
  context.translate(-lens.px, -lens.py);
  context.drawImage(lens.bitmap, 0, 0, screenW, screenH);
  drawings.forEach((drawing) => renderDrawing(context, drawing));
  context.restore();
  context.save();
  outline();
  context.lineWidth = 3;
  context.strokeStyle = "#d4d7dd";
  context.stroke();
  const cx = x + lensW / 2;
  if (Date.now() < lens.badgeUntil) {
    const label = `${Number.isInteger(lens.level) ? lens.level : lens.level.toFixed(2).replace(/0$/, "")}×`;
    context.font = "700 16px system-ui, sans-serif";
    const badgeW = context.measureText(label).width + 22;
    const badgeH = 26;
    const bx = cx - badgeW / 2;
    const by = y + lensH - badgeH - (lens.shape === "circle" ? lensH / 9 : 14);
    context.fillStyle = "rgba(27,34,51,0.85)";
    context.beginPath();
    context.roundRect(bx, by, badgeW, badgeH, badgeH / 2);
    context.fill();
    context.fillStyle = "#ffffff";
    context.textBaseline = "middle";
    context.fillText(label, bx + 11, by + badgeH / 2 + 1);
  }
  context.restore();
};

const MM = 96 / 25.4;

/** Ruler along start -> end (96 dpi): ticks every mm / mm / 1/16 inch, a number at every major tick. */
const drawRuler = (context: CanvasRenderingContext2D, drawing: ShapeDrawing) => {
  const dx = drawing.end.x - drawing.start.x;
  const dy = drawing.end.y - drawing.start.y;
  const length = Math.hypot(dx, dy);
  if (length < 2) return;
  const unit = drawing.style?.unit ?? 1;
  const thickness = 52;
  context.translate(drawing.start.x, drawing.start.y);
  context.rotate(Math.atan2(dy, dx));
  if (drawing.style?.fill) {
    context.fillStyle = "#ffffff";
    context.fillRect(0, 0, length, thickness);
  }
  context.lineWidth = 1.5;
  context.lineCap = "butt";
  context.strokeRect(0, 0, length, thickness);
  const step = unit === 2 ? 96 / 16 : MM;
  const perMajor = unit === 2 ? 16 : 10;
  const half = unit === 2 ? 8 : 5;
  context.fillStyle = drawing.color;
  context.font = '12px "PingFang TC", "Microsoft JhengHei", sans-serif';
  context.textAlign = "center";
  context.textBaseline = "top";
  context.lineWidth = 1;
  context.beginPath();
  for (let i = 0; i * step <= length; i += 1) {
    const x = i * step;
    const tick = i % perMajor === 0 ? 20 : i % half === 0 ? 14 : 8;
    context.moveTo(x, 0);
    context.lineTo(x, tick);
  }
  context.stroke();
  for (let i = perMajor; i * step <= length - 6; i += perMajor) {
    context.fillText(String(unit === 0 ? i : i / perMajor), i * step, 24);
  }
};

/** Half-circle protractor centered on drawing.start: outer scale 0 -> 180, inner 180 -> 0. */
const drawProtractor = (context: CanvasRenderingContext2D, drawing: ShapeDrawing) => {
  const radius = 180 * (drawing.style?.scale ?? 1);
  context.translate(drawing.start.x, drawing.start.y);
  context.beginPath();
  context.moveTo(-radius, 0);
  context.arc(0, 0, radius, Math.PI, Math.PI * 2);
  context.closePath();
  if (drawing.style?.fill) {
    context.fillStyle = "#ffffff";
    context.fill();
  }
  context.lineWidth = 1.5;
  context.stroke();
  context.fillStyle = drawing.color;
  context.lineWidth = 1;
  context.font = '11px "PingFang TC", "Microsoft JhengHei", sans-serif';
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.beginPath();
  for (let degree = 0; degree <= 180; degree += 1) {
    const angle = (-degree * Math.PI) / 180;
    const tick = degree % 10 === 0 ? 14 : degree % 5 === 0 ? 10 : 6;
    context.moveTo(Math.cos(angle) * radius, Math.sin(angle) * radius);
    context.lineTo(Math.cos(angle) * (radius - tick), Math.sin(angle) * (radius - tick));
  }
  context.moveTo(-8, 0);
  context.lineTo(8, 0);
  context.moveTo(0, -8);
  context.lineTo(0, 8);
  context.stroke();
  for (let degree = 0; degree <= 180; degree += 10) {
    const angle = (-degree * Math.PI) / 180;
    context.fillText(String(degree), Math.cos(angle) * (radius - 28), Math.sin(angle) * (radius - 28));
    context.fillText(String(180 - degree), Math.cos(angle) * (radius - 50), Math.sin(angle) * (radius - 50));
  }
};

/** Number marker text: 0 digits, 1 letters (A, B, ... Z, AA), 2 Roman numerals. */
const numberText = (value: number, label: number) => {
  if (label === 1) {
    let n = Math.max(1, value);
    let out = "";
    while (n > 0) {
      n -= 1;
      out = String.fromCharCode(65 + (n % 26)) + out;
      n = Math.floor(n / 26);
    }
    return out;
  }
  if (label === 2 && value > 0 && value < 4000) {
    const table: [number, string][] = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
    let n = value;
    let out = "";
    for (const [amount, symbol] of table) {
      while (n >= amount) {
        out += symbol;
        n -= amount;
      }
    }
    return out;
  }
  return String(value);
};

const renderDrawing = (context: CanvasRenderingContext2D, drawing: Drawing) => {
  if (drawing.rot) {
    const center = rotationCenter(drawing);
    context.save();
    context.translate(center.x, center.y);
    context.rotate(drawing.rot);
    context.translate(-center.x, -center.y);
    renderDrawingBase(context, drawing);
    context.restore();
    return;
  }
  renderDrawingBase(context, drawing);
};

const renderDrawingBase = (context: CanvasRenderingContext2D, drawing: Drawing) => {
  context.save();
  context.lineCap = "round";
  context.lineJoin = "round";
  context.lineWidth = drawing.width;
  context.strokeStyle = drawing.color;
  context.fillStyle = drawing.color;

  if (drawing.tool === "poly") {
    // Polyline arrow: plain segments, the last one ends in an arrow head.
    const pts = drawing.points;
    if (pts.length >= 2) {
      if (drawing.dash) context.setLineDash([drawing.width * 2.5 + 4, drawing.width * 2 + 4]);
      context.lineCap = "butt";
      context.beginPath();
      context.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length - 1; i += 1) context.lineTo(pts[i].x, pts[i].y);
      const last = pts[pts.length - 1];
      const prev = pts[pts.length - 2];
      const dx = last.x - prev.x;
      const dy = last.y - prev.y;
      const distance = Math.hypot(dx, dy);
      const headLength = Math.min(Math.max(26, 18 + drawing.width * 2.2), Math.max(distance * 0.6, 2));
      const ux = distance > 0 ? dx / distance : 1;
      const uy = distance > 0 ? dy / distance : 0;
      const baseX = last.x - ux * headLength * 0.8;
      const baseY = last.y - uy * headLength * 0.8;
      context.lineTo(baseX, baseY);
      context.stroke();
      context.setLineDash([]);
      const half = headLength * 0.55;
      const tailX = last.x - ux * headLength;
      const tailY = last.y - uy * headLength;
      context.beginPath();
      context.moveTo(last.x, last.y);
      context.lineTo(tailX - uy * half, tailY + ux * half);
      context.lineTo(tailX + uy * half, tailY - ux * half);
      context.closePath();
      context.fill();
    }
    context.restore();
    return;
  }

  if ("points" in drawing) {
    if (drawing.points.length < 2) {
      context.restore();
      return;
    }
    context.globalCompositeOperation =
      drawing.tool === "eraser" ? "destination-out" : "source-over";
    context.lineWidth = drawing.tool === "eraser" ? drawing.width * 12 : drawing.width;
    context.beginPath();
    context.moveTo(drawing.points[0].x, drawing.points[0].y);
    drawing.points.slice(1).forEach((point) => context.lineTo(point.x, point.y));
    context.stroke();
    context.restore();
    return;
  }

  if (drawing.tool === "text") {
    context.font = `${Math.max(18, drawing.width * 4)}px "PingFang TC", "Microsoft JhengHei", sans-serif`;
    if (drawing.outline) {
      context.lineWidth = Math.max(3, drawing.width * 0.5);
      context.strokeStyle = drawing.outline;
      context.strokeText(drawing.text, drawing.start.x, drawing.start.y);
    }
    context.fillText(drawing.text, drawing.start.x, drawing.start.y);
    context.restore();
    return;
  }

  if (drawing.tool === "number") {
    const radius = 14 + drawing.width * 2;
    const label = numberText(drawing.value, drawing.label ?? 0);
    context.beginPath();
    if (drawing.rounded) {
      const { x, y } = drawing.center;
      const corner = radius * 0.4;
      context.moveTo(x - radius + corner, y - radius);
      context.arcTo(x + radius, y - radius, x + radius, y + radius, corner);
      context.arcTo(x + radius, y + radius, x - radius, y + radius, corner);
      context.arcTo(x - radius, y + radius, x - radius, y - radius, corner);
      context.arcTo(x - radius, y - radius, x + radius, y - radius, corner);
      context.closePath();
    } else {
      context.arc(drawing.center.x, drawing.center.y, radius, 0, Math.PI * 2);
    }
    context.fill();
    context.fillStyle = "#ffffff";
    context.font = `${label.length >= 3 ? radius : Math.max(16, radius * 1.2)}px "PingFang TC", "Microsoft JhengHei", sans-serif`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(label, drawing.center.x, drawing.center.y);
    context.restore();
    return;
  }

  if (drawing.tool === "mosaic") {
    drawMosaic(context, drawing);
    context.restore();
    return;
  }
  if (drawing.tool === "ruler") {
    drawRuler(context, drawing);
    context.restore();
    return;
  }
  if (drawing.tool === "protractor") {
    drawProtractor(context, drawing);
    context.restore();
    return;
  }

  const shapeWidth = drawing.end.x - drawing.start.x;
  const shapeHeight = drawing.end.y - drawing.start.y;
  const style = drawing.style;
  if (drawing.tool === "arrow") {
    const kind = style?.arrow === 1 || style?.arrow === 2 ? style.arrow : 0;
    if (kind === 0 && !style?.dash) {
      drawTaperedArrow(context, drawing.start, drawing.end, drawing.width);
    } else {
      // Double / dot / dashed arrows: a (dashed) shaft that stops at the head bases, so the
      // round line ends do not poke out of the pointed tips, plus big filled heads.
      const dx = drawing.end.x - drawing.start.x;
      const dy = drawing.end.y - drawing.start.y;
      const distance = Math.hypot(dx, dy);
      if (distance >= 2) {
        const ux = dx / distance;
        const uy = dy / distance;
        const headLength = Math.min(Math.max(26, 18 + drawing.width * 2.2), distance * 0.45);
        const headHalf = headLength * 0.55;
        const head = (tipX: number, tipY: number, dirX: number, dirY: number) => {
          const baseX = tipX - dirX * headLength;
          const baseY = tipY - dirY * headLength;
          context.beginPath();
          context.moveTo(tipX, tipY);
          context.lineTo(baseX - dirY * headHalf, baseY + dirX * headHalf);
          context.lineTo(baseX + dirY * headHalf, baseY - dirX * headHalf);
          context.closePath();
          context.fill();
        };
        const overlap = headLength * 0.8;
        const shaftStart = kind === 1 ? { x: drawing.start.x + ux * overlap, y: drawing.start.y + uy * overlap } : drawing.start;
        const shaftEnd = { x: drawing.end.x - ux * overlap, y: drawing.end.y - uy * overlap };
        context.lineCap = "butt";
        if (style?.dash) context.setLineDash([drawing.width * 2.5 + 4, drawing.width * 2 + 4]);
        context.beginPath();
        context.moveTo(shaftStart.x, shaftStart.y);
        context.lineTo(shaftEnd.x, shaftEnd.y);
        context.stroke();
        context.setLineDash([]);
        head(drawing.end.x, drawing.end.y, ux, uy);
        if (kind === 1) head(drawing.start.x, drawing.start.y, -ux, -uy);
        if (kind === 2) {
          context.beginPath();
          context.arc(drawing.start.x, drawing.start.y, Math.max(5, drawing.width * 1.8), 0, Math.PI * 2);
          context.fill();
        }
      }
    }
    context.restore();
    return;
  }
  if (drawing.tool === "check-mark") {
    context.beginPath();
    context.moveTo(drawing.start.x, drawing.start.y + shapeHeight * 0.52);
    context.lineTo(drawing.start.x + shapeWidth * 0.38, drawing.end.y);
    context.lineTo(drawing.end.x, drawing.start.y);
    context.stroke();
    context.restore();
    return;
  }
  if (drawing.tool === "cross-mark") {
    context.beginPath();
    context.moveTo(drawing.start.x, drawing.start.y);
    context.lineTo(drawing.end.x, drawing.end.y);
    context.moveTo(drawing.end.x, drawing.start.y);
    context.lineTo(drawing.start.x, drawing.end.y);
    context.stroke();
    context.restore();
    return;
  }
  if (style?.dash) context.setLineDash([drawing.width * 2.5 + 4, drawing.width * 2 + 4]);
  context.beginPath();
  if (drawing.tool === "line") {
    context.moveTo(drawing.start.x, drawing.start.y);
    context.lineTo(drawing.end.x, drawing.end.y);
  } else if (drawing.tool === "rectangle") {
    context.rect(drawing.start.x, drawing.start.y, shapeWidth, shapeHeight);
  } else {
    context.ellipse(
      drawing.start.x + shapeWidth / 2,
      drawing.start.y + shapeHeight / 2,
      Math.abs(shapeWidth / 2),
      Math.abs(shapeHeight / 2),
      0,
      0,
      Math.PI * 2,
    );
  }
  context.stroke();
  context.setLineDash([]);
  if (drawing.tool === "line" && style?.measure) {
    // Measuring line: end ticks only (no number).
    const angle = Math.atan2(drawing.end.y - drawing.start.y, drawing.end.x - drawing.start.x);
    const tick = 8 + drawing.width;
    context.beginPath();
    for (const point of [drawing.start, drawing.end]) {
      context.moveTo(point.x - Math.sin(angle) * tick, point.y + Math.cos(angle) * tick);
      context.lineTo(point.x + Math.sin(angle) * tick, point.y - Math.cos(angle) * tick);
    }
    context.stroke();
  }
  context.restore();
};


type Bounds = { x1: number; y1: number; x2: number; y2: number };
type Action =
  | { kind: "add"; drawing?: Drawing }
  | { kind: "delete"; items: { index: number; drawing: Drawing }[] }
  | { kind: "move"; indices: number[]; dx: number; dy: number }
  | { kind: "recolor"; items: { index: number; from: string; to: string }[] }
  | { kind: "resize"; indices: number[]; before: Snapshot[]; after: Snapshot[] }
  | { kind: "value"; index: number; from: number; to: number };
type Snapshot = { points: Point[]; width: number; scale?: number; rot?: number; frot?: number };
type Handle = { id: string; x: number; y: number; ax: number; ay: number; sx: boolean; sy: boolean };

const measureContext = typeof document !== "undefined" ? document.createElement("canvas").getContext("2d") : null;

/** Calls `visit` with every point of a drawing (the points are changed in place). */
const forEachPoint = (drawing: Drawing, visit: (point: Point) => void) => {
  if ("points" in drawing) drawing.points.forEach(visit);
  else if ("center" in drawing) visit(drawing.center);
  else if ("end" in drawing) { visit(drawing.start); visit(drawing.end); }
  else visit(drawing.start);
};

const takeSnapshot = (drawing: Drawing): Snapshot => {
  const points: Point[] = [];
  forEachPoint(drawing, (point) => points.push({ x: point.x, y: point.y }));
  return { points, width: drawing.width, scale: "style" in drawing ? drawing.style?.scale : undefined, rot: drawing.rot, frot: drawing.frot };
};
const applySnapshot = (drawing: Drawing, snapshot: Snapshot) => {
  let i = 0;
  forEachPoint(drawing, (point) => { const saved = snapshot.points[i++]; if (saved) { point.x = saved.x; point.y = saved.y; } });
  drawing.width = snapshot.width;
  drawing.rot = snapshot.rot;
  drawing.frot = snapshot.frot;
  if (drawing.tool === "protractor") drawing.style = { ...drawing.style, scale: snapshot.scale };
};
/** Scales a drawing about (ax, ay): points move, text / number grow, the protractor radius follows. */
const scaleDrawing = (drawing: Drawing, saved: Snapshot, ax: number, ay: number, sx: number, sy: number, factor: number) => {
  let i = 0;
  forEachPoint(drawing, (p) => {
    const o = saved.points[i++];
    if (o) { p.x = ax + (o.x - ax) * sx; p.y = ay + (o.y - ay) * sy; }
  });
  if (drawing.tool === "text" || drawing.tool === "number") drawing.width = Math.max(1, saved.width * factor);
  if (drawing.tool === "protractor") drawing.style = { ...drawing.style, scale: Math.max(0.1, (saved.scale ?? 1) * factor) };
};

const baseBounds = (drawing: Drawing): Bounds => {
  const pad = Math.max(4, drawing.width / 2 + 3);
  if (drawing.tool === "text") {
    const size = Math.max(18, drawing.width * 4);
    let textWidth = drawing.text.length * size * 0.6;
    if (measureContext) {
      measureContext.font = `${size}px "PingFang TC", "Microsoft JhengHei", sans-serif`;
      textWidth = measureContext.measureText(drawing.text).width;
    }
    return { x1: drawing.start.x - 2, y1: drawing.start.y - size, x2: drawing.start.x + textWidth + 2, y2: drawing.start.y + size * 0.3 };
  }
  if (drawing.tool === "number") {
    const radius = 14 + drawing.width * 2;
    return { x1: drawing.center.x - radius, y1: drawing.center.y - radius, x2: drawing.center.x + radius, y2: drawing.center.y + radius };
  }
  if (drawing.tool === "protractor") {
    const radius = 180 * (drawing.style?.scale ?? 1);
    return { x1: drawing.start.x - radius - 4, y1: drawing.start.y - radius - 4, x2: drawing.start.x + radius + 4, y2: drawing.start.y + 10 };
  }
  if (drawing.tool === "ruler") {
    const dx = drawing.end.x - drawing.start.x;
    const dy = drawing.end.y - drawing.start.y;
    const length = Math.hypot(dx, dy) || 1;
    const nx = (-dy / length) * 52;
    const ny = (dx / length) * 52;
    const cx = [drawing.start.x, drawing.end.x, drawing.start.x + nx, drawing.end.x + nx];
    const cy = [drawing.start.y, drawing.end.y, drawing.start.y + ny, drawing.end.y + ny];
    return { x1: Math.min(...cx) - 3, y1: Math.min(...cy) - 3, x2: Math.max(...cx) + 3, y2: Math.max(...cy) + 3 };
  }
  const xs: number[] = [];
  const ys: number[] = [];
  forEachPoint(drawing, (point) => { xs.push(point.x); ys.push(point.y); });
  const extra = pad;
  return { x1: Math.min(...xs) - extra, y1: Math.min(...ys) - extra, x2: Math.max(...xs) + extra, y2: Math.max(...ys) + extra };
};

/** The point a drawing turns around: its start for the protractor, else the middle of its box. */
const rotationCenter = (drawing: Drawing): Point => {
  if (drawing.tool === "protractor") return { x: drawing.start.x, y: drawing.start.y };
  const b = baseBounds(drawing);
  return { x: (b.x1 + b.x2) / 2, y: (b.y1 + b.y2) / 2 };
};

const drawingBounds = (drawing: Drawing): Bounds => {
  const b = baseBounds(drawing);
  if (!drawing.rot) return b;
  const c = rotationCenter(drawing);
  const cos = Math.cos(drawing.rot);
  const sin = Math.sin(drawing.rot);
  const corners = [[b.x1, b.y1], [b.x2, b.y1], [b.x2, b.y2], [b.x1, b.y2]].map(([x, y]) => ({
    x: c.x + (x - c.x) * cos - (y - c.y) * sin,
    y: c.y + (x - c.x) * sin + (y - c.y) * cos,
  }));
  return { x1: Math.min(...corners.map((p) => p.x)), y1: Math.min(...corners.map((p) => p.y)), x2: Math.max(...corners.map((p) => p.x)), y2: Math.max(...corners.map((p) => p.y)) };
};

/** Tools whose rotation is baked into their points (the rest keep a `rot` angle). */
const rotatesPoints = (drawing: Drawing) => ["pen", "poly", "line", "arrow", "ruler"].includes(drawing.tool);

const distanceToSegment = (p: Point, a: Point, b: Point) => {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lengthSquared = dx * dx + dy * dy;
  const t = lengthSquared === 0 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lengthSquared));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
};

const hitDrawing = (drawing: Drawing, original: Point) => {
  if (drawing.tool === "eraser") return false;
  let point = original;
  if (drawing.rot) {
    const c = rotationCenter(drawing);
    const cos = Math.cos(-drawing.rot);
    const sin = Math.sin(-drawing.rot);
    point = { x: c.x + (original.x - c.x) * cos - (original.y - c.y) * sin, y: c.y + (original.x - c.x) * sin + (original.y - c.y) * cos };
  }
  const reach = Math.max(8, drawing.width / 2 + 6);
  if (drawing.tool === "pen" || drawing.tool === "poly") {
    const pts = drawing.points;
    if (pts.length === 1) return Math.hypot(point.x - pts[0].x, point.y - pts[0].y) <= reach;
    for (let i = 1; i < pts.length; i += 1) if (distanceToSegment(point, pts[i - 1], pts[i]) <= reach) return true;
    return false;
  }
  if (drawing.tool === "line" || drawing.tool === "arrow") return distanceToSegment(point, drawing.start, drawing.end) <= reach;
  const b = baseBounds(drawing);
  return point.x >= b.x1 && point.x <= b.x2 && point.y >= b.y1 && point.y <= b.y2;
};

const unionBounds = (list: Drawing[]): Bounds => {
  const boxes = list.map(drawingBounds);
  return { x1: Math.min(...boxes.map((b) => b.x1)), y1: Math.min(...boxes.map((b) => b.y1)), x2: Math.max(...boxes.map((b) => b.x2)), y2: Math.max(...boxes.map((b) => b.y2)) };
};
/** The rotation knob sits above the middle of the top edge. */
const ROTATE_OFFSET = 28;
const rotateKnob = (b: Bounds): Point => ({ x: (b.x1 + b.x2) / 2, y: b.y1 - ROTATE_OFFSET });

/** Turns every selected drawing by `angle` around `center`, starting from its saved snapshot. */
const rotateDrawing = (drawing: Drawing, saved: Snapshot, center: Point, angle: number) => {
  applySnapshot(drawing, saved);
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  const turn = (p: Point): Point => ({ x: center.x + (p.x - center.x) * cos - (p.y - center.y) * sin, y: center.y + (p.x - center.x) * sin + (p.y - center.y) * cos });
  if (rotatesPoints(drawing)) {
    forEachPoint(drawing, (p) => { const next = turn(p); p.x = next.x; p.y = next.y; });
    drawing.frot = (saved.frot ?? 0) + angle;
    return;
  }
  if (drawing.tool === "mosaic") return;
  const before = rotationCenter(drawing);
  const after = turn(before);
  forEachPoint(drawing, (p) => { p.x += after.x - before.x; p.y += after.y - before.y; });
  drawing.rot = (saved.rot ?? 0) + angle;
};

const turnPoint = (p: Point, c: Point, angle: number): Point => {
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  return { x: c.x + (p.x - c.x) * cos - (p.y - c.y) * sin, y: c.y + (p.x - c.x) * sin + (p.y - c.y) * cos };
};

/** A single turned object keeps its frame and handles turned with it. */
// p: the point the frame turns about, c: the center the rotate knob turns about, flat: points are baked (pen, arrow ...)
type Oriented = { p: Point; c: Point; rot: number; b: Bounds; flat: boolean };
const orientedOf = (list: Drawing[]): Oriented | null => {
  if (list.length !== 1) return null;
  const d = list[0];
  if (rotatesPoints(d)) {
    if (!d.frot) return null;
    // The first point turns with the object, so it serves as the frame's pivot.
    let pivot: Point | null = null;
    forEachPoint(d, (q) => { if (!pivot) pivot = q; });
    if (!pivot) return null;
    const pv: Point = pivot;
    let x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
    forEachPoint(d, (q) => {
      const l = turnPoint(q, pv, -(d.frot as number));
      x1 = Math.min(x1, l.x); y1 = Math.min(y1, l.y); x2 = Math.max(x2, l.x); y2 = Math.max(y2, l.y);
    });
    const outer = drawingBounds(d);
    let rx1 = Infinity, ry1 = Infinity, rx2 = -Infinity, ry2 = -Infinity;
    forEachPoint(d, (q) => { rx1 = Math.min(rx1, q.x); ry1 = Math.min(ry1, q.y); rx2 = Math.max(rx2, q.x); ry2 = Math.max(ry2, q.y); });
    const pad = Math.max(0, ((outer.x2 - outer.x1) - (rx2 - rx1)) / 2, ((outer.y2 - outer.y1) - (ry2 - ry1)) / 2);
    const b = { x1: x1 - pad, y1: y1 - pad, x2: x2 + pad, y2: y2 + pad };
    return { p: { x: pv.x, y: pv.y }, c: turnPoint({ x: (b.x1 + b.x2) / 2, y: (b.y1 + b.y2) / 2 }, pv, d.frot), rot: d.frot, b, flat: true };
  }
  if (!d.rot) return null;
  const c = rotationCenter(d);
  return { p: c, c, rot: d.rot as number, b: baseBounds(d), flat: false };
};

/** The eight resize handles around a selection; (ax, ay) is the fixed opposite point. */
const selectionHandles = (b: Bounds): Handle[] => {
  const mx = (b.x1 + b.x2) / 2;
  const my = (b.y1 + b.y2) / 2;
  return [
    { id: "nw", x: b.x1, y: b.y1, ax: b.x2, ay: b.y2, sx: true, sy: true },
    { id: "n", x: mx, y: b.y1, ax: mx, ay: b.y2, sx: false, sy: true },
    { id: "ne", x: b.x2, y: b.y1, ax: b.x1, ay: b.y2, sx: true, sy: true },
    { id: "e", x: b.x2, y: my, ax: b.x1, ay: my, sx: true, sy: false },
    { id: "se", x: b.x2, y: b.y2, ax: b.x1, ay: b.y1, sx: true, sy: true },
    { id: "s", x: mx, y: b.y2, ax: mx, ay: b.y1, sx: false, sy: true },
    { id: "sw", x: b.x1, y: b.y2, ax: b.x2, ay: b.y1, sx: true, sy: true },
    { id: "w", x: b.x1, y: my, ax: b.x2, ay: my, sx: true, sy: false },
  ];
};

export default function ScreenDrawing() {
  const { t } = useTranslation();
  const mode = new URLSearchParams(window.location.search).get("mode");
  const isToolbar = mode === "drawing-toolbar";
  const toolbarRef = useRef<HTMLElement>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const [orientation, setOrientation] = useState<ToolbarOrientation>("vertical");
  const [moreOpen, setMoreOpen] = useState(false);
  const [panelSide, setPanelSide] = useState<PanelSide>("right");
  const [monitorLogical, setMonitorLogical] = useState<{ width: number; height: number } | null>(null);
  const panelSideRef = useRef<PanelSide>("right");
  panelSideRef.current = panelSide;
  const orientationRef = useRef<ToolbarOrientation>("vertical");
  orientationRef.current = orientation;
  // After switching orientation the toolbar snaps to the screen edge it was dropped on.
  const snapRef = useRef<{
    until: number;
    edge: "top" | "bottom" | "left" | "right";
    monitor: { x: number; y: number; width: number; height: number; scale: number };
    cursorX: number;
    cursorY: number;
  } | null>(null);
  const forceResizeRef = useRef<() => void>(() => undefined);
  const startSnipRef = useRef<() => void>(() => undefined);
  const verifyBurstRef = useRef<() => void>(() => undefined);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const drawingsRef = useRef<Drawing[]>([]);
  const activeRef = useRef<Drawing | null>(null);
  const textEditorRef = useRef<TextEditor | null>(null);
  const textInputRef = useRef<HTMLInputElement>(null);
  const nextNumberRef = useRef(1);
  const [tool, setTool] = useState<Tool>("pen");
  const [color, setColor] = useState(COLORS[0]);
  const [width, setWidth] = useState(WIDTHS[1]);
  const minWidth = tool === "text" ? 15 : MIN_WIDTH;
  const maxWidth = tool === "text" ? 45 : MAX_WIDTH;
  const [canUndo, setCanUndo] = useState(false);
  const [canRedo, setCanRedo] = useState(false);
  const [operationHint, setOperationHint] = useState<{ text: string; ms?: number } | null>(null);
  const [probeMenu, setProbeMenu] = useState(false);
  const probe = useOverlayProbe();
  useEffect(() => {
    if (!operationHint) return;
    const timer = window.setTimeout(() => setOperationHint(null), operationHint.ms ?? 1800);
    return () => window.clearTimeout(timer);
  }, [operationHint]);
  const [keyDisplayEnabled, setKeyDisplayEnabled] = useState(true);
  const [zoomActive, setZoomActive] = useState(false);
  const [selectionState, setSelectionState] = useState<DrawingSelectionPayload>({
    count: 0,
    grouped: false,
  });
  const [textEditor, setTextEditor] = useState<TextEditor | null>(null);
  const toolbarItems = useDrawingToolbar((state) => state.items);
  const iconSize = useDrawingToolbar((state) => state.iconSize);
  const side = useDrawingToolbar((state) => state.side);
  const numberStyle = useDrawingToolbar((state) => state.numberStyle);
  const setNumberStyle = useDrawingToolbar((state) => state.setNumberStyle);
  const numberLabel = useDrawingToolbar((state) => state.numberLabel);
  const setNumberLabel = useDrawingToolbar((state) => state.setNumberLabel);
  const arrowStyle = useDrawingToolbar((state) => state.arrowStyle);
  const setArrowStyle = useDrawingToolbar((state) => state.setArrowStyle);
  const lineKind = useDrawingToolbar((state) => state.lineKind);
  const setLineKind = useDrawingToolbar((state) => state.setLineKind);
  const lineDash = useDrawingToolbar((state) => state.lineDash);
  const setLineDash = useDrawingToolbar((state) => state.setLineDash);
  const rulerUnit = useDrawingToolbar((state) => state.rulerUnit);
  const setRulerUnit = useDrawingToolbar((state) => state.setRulerUnit);
  const arrowDash = useDrawingToolbar((state) => state.arrowDash);
  const setArrowDash = useDrawingToolbar((state) => state.setArrowDash);
  const shapeDash = useDrawingToolbar((state) => state.shapeDash);
  const setShapeDash = useDrawingToolbar((state) => state.setShapeDash);
  const rulerBg = useDrawingToolbar((state) => state.rulerBg);
  const setRulerBg = useDrawingToolbar((state) => state.setRulerBg);
  const textOutline = useDrawingToolbar((state) => state.textOutline);
  const setTextOutline = useDrawingToolbar((state) => state.setTextOutline);
  const hoverEdit = useDrawingToolbar((state) => state.hoverEdit);
  const radialShortcut = useDrawingToolbar((state) => state.radialShortcut);
  const radialRightClick = useDrawingToolbar((state) => state.radialRightClick);
  const radialStyle = useDrawingToolbar((state) => state.radialStyle);
  const radialColors = useDrawingToolbar((state) => state.radialColors);
  useEffect(() => {
    if (!isToolbar) return;
    const variables = drawingThemeVariables(radialStyle);
    for (const [key, value] of Object.entries(variables)) {
      document.documentElement.style.setProperty(key, String(value));
    }
    return () => {
      for (const key of Object.keys(variables)) document.documentElement.style.removeProperty(key);
    };
  }, [isToolbar, radialStyle]);
  useEffect(() => {
    if (!isToolbar) return;
    void invoke("set_drawing_radial_menu", {
      shortcut: radialShortcut,
      rightClick: radialRightClick,
      style: radialStyle,
      colors: radialColors,
      tools: toolbarItems.filter((item) => item.visible && isDrawingToolItem(item.id)).map((item) => item.id),
    }).catch(console.error);
  }, [isToolbar, radialShortcut, radialRightClick, radialStyle, radialColors, toolbarItems]);
  useEffect(() => {
    if (!isToolbar) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.target instanceof Element && event.target.closest("textarea, input:not([type='range']), [contenteditable='true']")) return;
      if (event.key === "Delete" && tool !== "pointer") {
        event.preventDefault();
        void invoke("mac_drawing_delete").catch(console.error);
        return;
      }
      const action = radialToolbarKeyAction(event, radialShortcut, tool === "pointer");
      if (!action) return;
      event.preventDefault();
      event.stopPropagation();
      // Suppress browser button/slider defaults even on auto-repeat.
      if (!event.repeat) void invoke("drawing_radial_menu_action", { cancel: action === "cancel" }).catch(console.error);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [isToolbar, radialShortcut, tool]);
  useEffect(() => {
    void invoke("set_drawing_hover_edit", { preferences: hoverEdit }).catch(console.error);
  }, [hoverEdit]);
  const isTextEditorOpen = textEditor !== null;
  const drawingUndoShortcut = useKeyEvent((state) => state.drawingUndoShortcut);
  const drawingCloseShortcut = useKeyEvent((state) => state.drawingCloseShortcut);
  const closeShortcutLabel = formatShortcut(drawingCloseShortcut);
  const undoShortcutLabel = formatShortcut(drawingUndoShortcut);
  const drawingZoomShortcut = useKeyEvent((state) => state.drawingZoomShortcut);
  const toolbarColors = useDrawingToolbar((state) => state.toolbarColors);
  const zoomShortcutLabel = formatShortcut(drawingZoomShortcut);

  // Canvas mode (macOS): which screen's canvas this window is, and the strokes undone so far.
  const canvasIndex = Number(new URLSearchParams(window.location.search).get("i") ?? 0) || 0;
  const histRef = useRef<Action[]>([]);
  const redoActRef = useRef<Action[]>([]);
  const selectedRef = useRef<number[]>([]);
  const dragRef = useRef<
    | { kind: "move"; last: Point; dx: number; dy: number }
    | { kind: "box"; start: Point; end: Point }
    | { kind: "resize"; handle: Handle; before: Snapshot[]; scaleX: number; scaleY: number; oriented?: { p: Point; rot: number; flat?: Snapshot[] } }
    | { kind: "rotate"; center: Point; startAngle: number; before: Snapshot[]; angle: number }
    | null
  >(null);
  const hoverEditRef = useRef(false);
  const shiftHeldRef = useRef(false);
  const [numberUi, setNumberUi] = useState<{ x: number; y: number; index: number } | null>(null);
  const numberUiKey = useRef("");
  const wheelRef = useRef<{ indices: number[]; before: Snapshot[]; timer: number } | null>(null);
  /** Screen magnifier: a snapshot of this screen shown enlarged around the cursor. */
  const zoomRef = useRef<{ bitmap: ImageBitmap; level: number; ox: number; oy: number; px: number; py: number; base: number } | null>(null);
  const zoomLayerRef = useRef<HTMLCanvasElement | null>(null);
  const zoomTimerRef = useRef(0);
  const lensRef = useRef<LensState | null>(null);
  const lensBadgeTimerRef = useRef(0);
  const zoomGenRef = useRef(0);
  const toolRef = useRef<Tool>("pen");
  const applyMoveRef = useRef<(point: Point) => void>(() => undefined);
  const backgroundRef = useRef<ImageBitmap | null>(null);
  const numberLookRef = useRef({ rounded: false, label: 0 });
  // arrow kind, arrow dashed, line bits (1 measure, 2 dashed), shape dashed
  // arrow kind, arrow dashed, line bits (1 measure, 2 dashed), ruler unit, shape dashed, ruler fill
  const extraStylesRef = useRef<number[]>([0, 0, 0, 1, 0, 1]);
  const armedRef = useRef<"ruler" | "poly" | null>(null);
  const mosaicSourceRef = useRef<{ bitmap: ImageBitmap; scale: number } | null>(null);
  /** The mosaic tool needs a picture of the screen; ask the native side for one. */
  const loadMosaicSource = useCallback(async () => {
    try {
      const buffer = await invoke<ArrayBuffer>("mac_drawing_capture_screen", { index: canvasIndex });
      const bitmap = await createImageBitmap(new Blob([buffer], { type: "image/png" }));
      mosaicSourceRef.current = { bitmap, scale: bitmap.width / Math.max(1, window.innerWidth) };
    } catch (error) {
      console.error(error);
    }
  }, [canvasIndex]);
  const cancelArmed = useCallback(() => {
    if (armedRef.current) {
      armedRef.current = null;
      activeRef.current = null;
    }
  }, []);
  const textOutlineRef = useRef<string | null>(null);
  const [radial, setRadial] = useState<{ x: number; y: number } | null>(null);
  const radialRef = useRef(radial);
  radialRef.current = radial;
  const [radialConfig, setRadialConfig] = useState<{ tools: string[]; rightClick: boolean; style: string; colors: string[] }>({
    tools: [], rightClick: true, style: "pearl", colors: [],
  });
  const closeRadial = useCallback(() => {
    setRadial(null);
    void invoke("mac_drawing_radial_closed").catch(console.error);
  }, []);
  /** A stroke was finished here: tell the native side so undo / redo work across screens. */
  const notifyHistory = useCallback((action: Action = { kind: "add" }) => {
    histRef.current.push(action);
    redoActRef.current = [];
    void invoke("mac_drawing_push", { index: canvasIndex }).catch(console.error);
  }, [canvasIndex]);
  /** Tells the toolbar / native side how many objects are selected on this screen. */
  const reportSelection = useCallback(() => {
    const list = selectedRef.current.map((index) => drawingsRef.current[index]).filter(Boolean);
    const colors = new Set(list.map((item) => item.color));
    void invoke("mac_drawing_selection", {
      index: canvasIndex,
      count: list.length,
      color: colors.size === 1 ? [...colors][0] : null,
    }).catch(console.error);
  }, [canvasIndex]);
  const clearSelection = useCallback(() => {
    if (selectedRef.current.length === 0) return;
    selectedRef.current = [];
    reportSelection();
  }, [reportSelection]);

  useEffect(() => {
    if (!isToolbar) return;
    void invoke<boolean>("get_key_display_enabled")
      .then(setKeyDisplayEnabled)
      .catch((error) => console.error("Failed to read key display state:", error));
    const listeningListener = listen<boolean>("listening-toggle", (event) => {
      setKeyDisplayEnabled(event.payload);
    });
    return () => {
      void listeningListener.then((unlisten) => unlisten());
    };
  }, [isToolbar]);

  useEffect(() => {
    const toolListener = listen<ToolChangedPayload>("drawing-tool-changed", (event) => {
      setTool(event.payload.tool);
      if (isToolbar && useDrawingToolbar.getState().toolHints && TOOL_HINTS[event.payload.tool as DrawingTool]) {
        void invoke("tool_hint_show", { text: translate(useLocale.getState().locale, TOOL_HINTS[event.payload.tool as DrawingTool]), ms: 4000 }).catch(console.error);
      }
    });
    const zoomListener = listen<boolean>("drawing-zoom-changed", (event) => {
      setZoomActive(event.payload);
    });
    // One key press can arrive by more than one route: choosing the current tool again does nothing, and
    // `snip_start` ignores a second call.
    const runHotkey = (picked: HotkeyItem) => {
      if (picked === "snip") startSnipRef.current();
      else if (picked !== toolRef.current) void invoke("drawing_set_tool", { tool: picked }).catch(console.error);
    };
    // Windows: the native drawing surface forwards the key (slot in the 1…= row, -1 for T) to the toolbar.
    // The global key listener (all systems) sends the same event.
    const hotkeyListener = listen<{ slot: number }>("drawing-hotkey", (event) => {
      if (!isToolbar) return;
      const picked = hotkeyItemForSlot(event.payload.slot, useDrawingToolbar.getState().items);
      if (picked) runHotkey(picked);
    });
    // After a click on a tool button the keyboard focus is in the toolbar window, not on the canvas.
    const onToolbarKey = (event: KeyboardEvent) => {
      if (event.repeat || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey || toolRef.current === "pointer") return;
      if (event.target instanceof HTMLInputElement && event.target.type !== "range") return;
      const picked = hotkeyItemForCode(event.code, useDrawingToolbar.getState().items);
      if (!picked) return;
      event.preventDefault();
      runHotkey(picked);
    };
    if (isToolbar) window.addEventListener("keydown", onToolbarKey);
    return () => {
      window.removeEventListener("keydown", onToolbarKey);
      void toolListener.then((unlisten) => unlisten());
      void zoomListener.then((unlisten) => unlisten());
      void hotkeyListener.then((unlisten) => unlisten());
    };
  }, []);

  const redraw = useCallback(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    context.clearRect(0, 0, canvas.width, canvas.height);
    const zoom = zoomRef.current;
    if (zoom) {
      // View = the screen snapshot magnified by `level`, its top-left at world (ox, oy). New drawings
      // made while magnified are drawn on a layer in world space and shown on top.
      const w = window.innerWidth;
      const h = window.innerHeight;
      const dpr = canvas.width / Math.max(1, w);
      const L = zoom.level;
      context.save();
      context.setTransform(dpr * L, 0, 0, dpr * L, -zoom.ox * L * dpr, -zoom.oy * L * dpr);
      context.drawImage(zoom.bitmap, 0, 0, w, h);
      context.restore();
      let layer = zoomLayerRef.current;
      if (!layer) { layer = document.createElement("canvas"); zoomLayerRef.current = layer; }
      if (layer.width !== canvas.width || layer.height !== canvas.height) { layer.width = canvas.width; layer.height = canvas.height; }
      const layerContext = layer.getContext("2d");
      if (layerContext) {
        layerContext.setTransform(1, 0, 0, 1, 0, 0);
        layerContext.clearRect(0, 0, layer.width, layer.height);
        layerContext.setTransform(dpr * L, 0, 0, dpr * L, -zoom.ox * L * dpr, -zoom.oy * L * dpr);
        drawingsRef.current.slice(zoom.base).forEach((drawing) => renderDrawing(layerContext, drawing));
        if (activeRef.current) renderDrawing(layerContext, activeRef.current);
        context.save();
        context.setTransform(1, 0, 0, 1, 0, 0);
        context.drawImage(layer, 0, 0);
        context.restore();
      }
      return;
    }
    if (backgroundRef.current) context.drawImage(backgroundRef.current, 0, 0, window.innerWidth, window.innerHeight);
    drawingsRef.current.forEach((drawing) => renderDrawing(context, drawing));
    if (activeRef.current) renderDrawing(context, activeRef.current);
    // Selection frames and the rubber band of a box selection.
    context.save();
    context.lineWidth = 1.5;
    context.strokeStyle = "#3b82f6";
    context.setLineDash([6, 4]);
    selectedRef.current.forEach((index) => {
      const drawing = drawingsRef.current[index];
      if (!drawing) return;
      if (orientedOf([drawing]) && selectedRef.current.length === 1) return;
      const b = drawingBounds(drawing);
      context.strokeRect(b.x1, b.y1, b.x2 - b.x1, b.y2 - b.y1);
    });
    const chosen = selectedRef.current.map((index) => drawingsRef.current[index]).filter(Boolean);
    // +/- buttons next to a selected number marker.
    const numberIndex = selectedRef.current.find((index) => drawingsRef.current[index]?.tool === "number");
    let nextUi: { x: number; y: number; index: number } | null = null;
    if (numberIndex !== undefined && !dragRef.current) {
      const nb = drawingBounds(drawingsRef.current[numberIndex]);
      nextUi = { x: Math.round(nb.x2 + 10), y: Math.round((nb.y1 + nb.y2) / 2), index: numberIndex };
    }
    const uiKey = nextUi ? `${nextUi.x},${nextUi.y},${nextUi.index}` : "";
    if (uiKey !== numberUiKey.current) {
      numberUiKey.current = uiKey;
      setNumberUi(nextUi);
    }
    if (chosen.length > 0) {
      const oriented = orientedOf(chosen);
      const u = oriented ? oriented.b : unionBounds(chosen);
      context.save();
      if (oriented) {
        context.translate(oriented.p.x, oriented.p.y);
        context.rotate(oriented.rot);
        context.translate(-oriented.p.x, -oriented.p.y);
        context.strokeRect(u.x1, u.y1, u.x2 - u.x1, u.y2 - u.y1);
      }
      context.setLineDash([]);
      context.fillStyle = "#ffffff";
      const knob = rotateKnob(u);
      context.beginPath();
      context.moveTo(knob.x, u.y1);
      context.lineTo(knob.x, knob.y + 6);
      context.stroke();
      context.beginPath();
      context.arc(knob.x, knob.y, 6, 0, Math.PI * 2);
      context.fill();
      context.stroke();
      selectionHandles(u).forEach((h) => {
        context.fillRect(h.x - 4, h.y - 4, 8, 8);
        context.strokeRect(h.x - 4, h.y - 4, 8, 8);
      });
      context.restore();
    }
    const drag = dragRef.current;
    if (drag && drag.kind === "box") {
      context.fillStyle = "rgba(59,130,246,0.12)";
      const x = Math.min(drag.start.x, drag.end.x);
      const y = Math.min(drag.start.y, drag.end.y);
      const w = Math.abs(drag.end.x - drag.start.x);
      const h = Math.abs(drag.end.y - drag.start.y);
      context.fillRect(x, y, w, h);
      context.strokeRect(x, y, w, h);
    }
    const lens = lensRef.current;
    if (lens) {
      const shown = drawingsRef.current.slice();
      if (activeRef.current && !shown.includes(activeRef.current as Drawing)) shown.push(activeRef.current as Drawing);
      drawLens(context, lens, shown);
    }
    context.restore();
  }, []);

  const updateTextEditor = useCallback((editor: TextEditor | null) => {
    if (!!editor !== !!textEditorRef.current) void invoke("mac_drawing_set_editing", { editing: !!editor }).catch(console.error);
    textEditorRef.current = editor;
    setTextEditor(editor);
  }, []);

  const finishTextEditor = useCallback(
    (save: boolean) => {
      const editor = textEditorRef.current;
      if (!editor) return;
      if (save && editor.value.trim()) {
        drawingsRef.current.push({
          tool: "text",
          start: editor.start,
          text: editor.value.trim(),
          color: editor.color,
          width: editor.width,
          outline: textOutlineRef.current,
        });
        redraw();
        notifyHistory();
      }
      updateTextEditor(null);
      void invoke("activate_drawing_toolbar");
    },
    [notifyHistory, redraw, updateTextEditor],
  );

  useEffect(() => {
    if (!isTextEditorOpen) return;

    void invoke("activate_drawing_canvas").finally(() => {
      window.requestAnimationFrame(() => {
        textInputRef.current?.focus();
      });
    });
  }, [isTextEditorOpen]);

  const resizeCanvas = useCallback(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const scale = window.devicePixelRatio || 1;
    canvas.width = Math.round(window.innerWidth * scale);
    canvas.height = Math.round(window.innerHeight * scale);
    canvas.style.width = `${window.innerWidth}px`;
    canvas.style.height = `${window.innerHeight}px`;
    canvas.getContext("2d")?.setTransform(scale, 0, 0, scale, 0, 0);
    redraw();
  }, [redraw]);

  useEffect(() => {
    document.documentElement.classList.add("drawing-page");
    document.body.classList.add("drawing-page");
    if (isToolbar) {
      document.documentElement.classList.add("drawing-toolbar-page");
      document.body.classList.add("drawing-toolbar-page");
      // macOS: the toolbar window is transparent so the rounded corners show.
      if (/Mac/i.test(navigator.userAgent)) document.documentElement.classList.add("toolbar-transparent");
    }
    return () => {
      document.documentElement.classList.remove("drawing-page", "drawing-toolbar-page", "toolbar-transparent");
      document.body.classList.remove("drawing-page", "drawing-toolbar-page");
    };
  }, [isToolbar]);

  // A horizontal toolbar has no room for messages inside its window: show them in the bubble.
  useEffect(() => {
    if (!isToolbar || orientation !== "horizontal" || !operationHint) return;
    void invoke("tool_hint_show", { text: operationHint.text, ms: operationHint.ms ?? 1800 }).catch(console.error);
  }, [isToolbar, orientation, operationHint]);

  const refreshMonitor = useCallback(async () => {
    try {
      const monitor = await currentMonitor();
      if (monitor) {
        setMonitorLogical({
          width: monitor.size.width / monitor.scaleFactor,
          height: monitor.size.height / monitor.scaleFactor,
        });
      }
    } catch (error) {
      console.error("Failed to read the toolbar monitor:", error);
    }
  }, []);

  useEffect(() => {
    if (isToolbar) void refreshMonitor();
  }, [isToolbar, refreshMonitor]);

  // Orientation, icon size or the open "…" panel change the toolbar size: re-measure.
  useEffect(() => {
    if (!isToolbar) return;
    const frame = window.requestAnimationFrame(() => window.requestAnimationFrame(() => forceResizeRef.current()));
    return () => window.cancelAnimationFrame(frame);
  }, [isToolbar, orientation, moreOpen, panelSide, iconSize, monitorLogical]);

  /** Puts the toolbar in the layout of the chosen opening side (top/bottom = horizontal). */
  const applySideLayout = useCallback(async (target: string) => {
    setMoreOpen(false);
    if (target !== "top" && target !== "bottom") {
      snapRef.current = null;
      setOrientation("vertical");
      return;
    }
    try {
      const monitor = await currentMonitor();
      if (monitor) {
        const area = monitor.workArea ?? { position: monitor.position, size: monitor.size };
        snapRef.current = {
          until: Date.now() + 3000,
          edge: target,
          monitor: {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width,
            height: area.size.height,
            scale: monitor.scaleFactor,
          },
          cursorX: area.position.x + area.size.width / 2,
          cursorY: area.position.y,
        };
      }
    } catch (error) {
      console.error("Failed to prepare the toolbar side layout:", error);
    }
    setOrientation("horizontal");
    // Already horizontal: the size does not change, so ask for a measure to trigger the snap.
    [80, 400].forEach((delay) => window.setTimeout(() => forceResizeRef.current(), delay));
  }, []);

  useEffect(() => {
    if (!isToolbar) return;
    const { lastEdge } = useDrawingToolbar.getState();
    void applySideLayout(side === "top" || side === "bottom" ? side : lastEdge ?? side);
  }, [isToolbar, side, applySideLayout]);

  useEffect(() => {
    if (!isToolbar) return;
    const unlisten = listen("drawing-toolbar-reset-orientation", () => {
      const { side: chosen, lastEdge } = useDrawingToolbar.getState();
      // Reopen the way it was closed (horizontal on the top/bottom edge) unless the side setting says otherwise.
      void applySideLayout(chosen === "top" || chosen === "bottom" ? chosen : lastEdge ?? chosen);
    });
    return () => void unlisten.then((fn) => fn());
  }, [isToolbar, applySideLayout]);

  useEffect(() => {
    if (!isToolbar) return;
    void invoke("drawing_set_text_outline", {
      color: textOutline.enabled ? textOutline.color : null,
    }).catch(console.error);
  }, [isToolbar, textOutline]);

  // Keep the native overlay's number marker style in sync with the saved choice.
  useEffect(() => {
    if (!isToolbar) return;
    void invoke("drawing_set_number_style", { rounded: numberStyle === "rounded", label: numberLabel === "letters" ? 1 : numberLabel === "roman" ? 2 : 0 }).catch(console.error);
  }, [isToolbar, numberStyle, numberLabel]);

  // Arrow style (0 single, 1 double, 2 dot), line style (bit 0 measuring, bit 1 dashed), ruler unit.
  useEffect(() => {
    if (!isToolbar) return;
    void invoke("drawing_set_extra_styles", {
      arrow: arrowStyle === "double" ? 1 : arrowStyle === "dot" ? 2 : arrowStyle === "poly" ? 3 : 0,
      arrowDash: arrowDash === "dashed" ? 1 : 0,
      line: (lineKind === "measure" ? 1 : 0) + (lineDash === "dashed" ? 2 : 0),
      ruler: rulerUnit === "mm" ? 0 : rulerUnit === "in" ? 2 : 1,
      shapeDash: shapeDash === "dashed" ? 1 : 0,
      rulerFill: rulerBg === "opaque" ? 1 : 0,
    }).catch(console.error);
  }, [isToolbar, arrowStyle, arrowDash, lineKind, lineDash, rulerUnit, shapeDash, rulerBg]);

  /** Dragging ends: near the top/bottom edge of a screen the toolbar becomes horizontal. */
  const handleToolbarDrag = useCallback(async () => {
    await invoke("start_drawing_toolbar_drag").catch(console.error);
    // On macOS starting the drag returns at once (on Windows it returns when the button is
    // released), so wait until the window has stopped moving before deciding where it was dropped.
    if (/Mac/i.test(navigator.userAgent)) {
      const win = getCurrentWindow();
      const begin = Date.now();
      let last = await win.outerPosition();
      let moved = false;
      let still = 0;
      while (Date.now() - begin < 60000) {
        await new Promise((resolve) => window.setTimeout(resolve, 80));
        const now = await win.outerPosition();
        if (now.x !== last.x || now.y !== last.y) {
          moved = true;
          still = 0;
          last = now;
        } else {
          still += 1;
        }
        if (!moved && Date.now() - begin > 1500) return;
        if (moved && still >= 5) break;
      }
    }
    verifyBurstRef.current();
    try {
      const [cursor, monitors] = await Promise.all([cursorPosition(), availableMonitors()]);
      const monitor = monitors.find((item) =>
        cursor.x >= item.position.x && cursor.x < item.position.x + item.size.width &&
        cursor.y >= item.position.y && cursor.y < item.position.y + item.size.height);
      if (!monitor) return;
      void refreshMonitor();
      // Sensing zones (fractions of the screen): left/right strips -> vertical, top/bottom
      // strips -> horizontal, the middle keeps whatever the toolbar is and lets it float.
      const { x: mx, y: my } = monitor.position;
      const { width: mw, height: mh } = monitor.size;
      const area = monitor.workArea ?? { position: monitor.position, size: monitor.size };
      // macOS: measure from the work area, so the zone sits above the Dock / below the menu bar.
      const isMac = /Mac/i.test(navigator.userAgent);
      const zx = isMac ? area.position.x : mx;
      const zy = isMac ? area.position.y : my;
      const zw = isMac ? area.size.width : mw;
      const zh = isMac ? area.size.height : mh;
      const inLeft = cursor.x - zx < mw * 0.09;
      const inRight = zx + zw - cursor.x < mw * 0.085;
      const inTop = cursor.y - zy < mh * 0.06;
      const inBottom = zy + zh - cursor.y < mh * (isMac ? 0.12 : 0.095);
      let target = orientationRef.current;
      let edge: "top" | "bottom" | "left" | "right" = "top";
      if (inLeft || inRight) {
        target = "vertical";
        edge = inLeft ? "left" : "right";
      } else if (inTop || inBottom) {
        target = "horizontal";
        edge = inTop ? "top" : "bottom";
      } else {
        return;
      }
      if (target === orientationRef.current) return;
      snapRef.current = {
        until: Date.now() + 1500,
        edge,
        monitor: {
          x: area.position.x,
          y: area.position.y,
          width: area.size.width,
          height: area.size.height,
          scale: monitor.scaleFactor,
        },
        cursorX: cursor.x,
        cursorY: cursor.y,
      };
      setMoreOpen(false);
      setOrientation(target);
      useDrawingToolbar.getState().setLastEdge(target === "horizontal" && (edge === "top" || edge === "bottom") ? edge : null);
    } catch (error) {
      console.error("Failed to decide the toolbar orientation:", error);
    }
  }, [refreshMonitor]);

  /** Opens/closes the "…" panel on the side of the toolbar that has room on screen. */
  const toggleMore = useCallback(async () => {
    if (moreOpen) {
      setMoreOpen(false);
      return;
    }
    try {
      const win = getCurrentWindow();
      const [monitor, position, size] = await Promise.all([currentMonitor(), win.outerPosition(), win.outerSize()]);
      if (monitor) {
        const centerX = position.x + size.width / 2 - (monitor.position.x + monitor.size.width / 2);
        const centerY = position.y + size.height / 2 - (monitor.position.y + monitor.size.height / 2);
        setPanelSide(orientationRef.current === "vertical"
          ? (centerX < 0 ? "right" : "left")
          : (centerY < 0 ? "bottom" : "top"));
      }
    } catch (error) {
      console.error("Failed to decide the panel side:", error);
    }
    setMoreOpen(true);
  }, [moreOpen]);

  useEffect(() => {
    if (isToolbar) {
      let lastKey = "";
      const applySnap = async () => {
        const snap = snapRef.current;
        const shell = shellRef.current;
        if (!snap || !shell) return;
        if (Date.now() > snap.until) {
          snapRef.current = null;
          return;
        }
        const rect = shell.getBoundingClientRect();
        const w = Math.ceil(rect.width * snap.monitor.scale);
        const h = Math.ceil(rect.height * snap.monitor.scale);
        const margin = Math.round(8 * snap.monitor.scale);
        const { x, y, width, height } = snap.monitor;
        const clampX = (value: number) => Math.min(Math.max(value, x + margin), Math.max(x + margin, x + width - w - margin));
        const clampY = (value: number) => Math.min(Math.max(value, y + margin), Math.max(y + margin, y + height - h - margin));
        let targetX = clampX(snap.cursorX - Math.round(w / 2));
        let targetY = y + margin;
        if (snap.edge === "bottom") targetY = y + height - h - margin;
        else if (snap.edge === "left") targetX = x + margin;
        else if (snap.edge === "right") targetX = x + width - w - margin;
        if (snap.edge === "left" || snap.edge === "right") targetY = clampY(y + margin);
        await invoke("place_drawing_toolbar", { x: targetX, y: targetY }).catch(console.error);
      };
      const resizeToolbar = (force = false) => {
        const shell = shellRef.current;
        if (!shell) return;
        // Not scrollHeight/scrollWidth: they would include the hidden measuring copy of
        // every tool, which is taller than the visible toolbar and left a blank strip.
        const rect = shell.getBoundingClientRect();
        const width = Math.ceil(rect.width);
        const height = Math.ceil(rect.height);
        const key = `${width}x${height}`;
        if (width <= 0 || height <= 0 || (!force && key === lastKey)) return;
        lastKey = key;
        void invoke("resize_drawing_toolbar", {
          width,
          height,
          anchorRight: panelSideRef.current === "left",
          anchorBottom: panelSideRef.current === "top",
          devicePixelRatio: window.devicePixelRatio,
        }).then(() => applySnap()).catch(console.error);
      };
      forceResizeRef.current = () => resizeToolbar(true);
      // When the window ends up with a different size than the content (e.g. after a DPI
      // change between monitors), measure again. Bounded so it can never loop.
      let fixes = 0;
      const verifyFit = (limited: boolean) => {
        const shell = shellRef.current;
        if (!shell) return;
        const rect = shell.getBoundingClientRect();
        const off = Math.abs(window.innerHeight - rect.height) > 2 || Math.abs(window.innerWidth - rect.width) > 2;
        if (!off) {
          fixes = 0;
          return;
        }
        if (!limited || fixes < 5) {
          fixes += 1;
          resizeToolbar(true);
        }
      };
      // After a drag or a DPI change the webview can report its new scale a moment late:
      // keep checking for a few seconds so the window always ends up the size of its content.
      verifyBurstRef.current = () => {
        [100, 300, 700, 1200, 2000, 3500].forEach((delay) => window.setTimeout(() => verifyFit(false), delay));
      };
      let verifyTimer = 0;
      const onWindowResize = () => {
        window.clearTimeout(verifyTimer);
        verifyTimer = window.setTimeout(() => verifyFit(true), 150);
      };
      window.addEventListener("resize", onWindowResize);
      const observer = new ResizeObserver(() => resizeToolbar());
      if (shellRef.current) observer.observe(shellRef.current);
      window.requestAnimationFrame(() => window.requestAnimationFrame(() => resizeToolbar()));
      [50, 200, 600, 1200].forEach((delay) =>
        window.setTimeout(() => resizeToolbar(), delay),
      );
      const resizeRequestListener = listen("drawing-toolbar-resize-request", () => {
        resizeToolbar(true);
      });
      const radialSnipListener = listen("drawing-radial-snip", () => startSnipRef.current());
      const scaleListener = getCurrentWindow().onScaleChanged(() => {
        window.requestAnimationFrame(() => {
          void refreshMonitor();
          [0, 150, 500].forEach((delay) => window.setTimeout(() => resizeToolbar(true), delay));
          verifyBurstRef.current();
        });
      });
      const historyListener = listen<{ canUndo: boolean; canRedo: boolean }>("drawing-history", (event) => {
        setCanUndo(event.payload.canUndo);
        setCanRedo(event.payload.canRedo);
      });
      const hintListener = listen<{ object: boolean; tool: Tool; width: number }>("drawing-operation-hint", (event) => {
        setOperationHint({ text: event.payload.object ? t("Resizing Object")
          : `${t(DRAWING_TOOL_BY_ID[event.payload.tool].label)}: ${event.payload.width}` });
      });
      const zoomErrorListener = listen<string>("drawing-zoom-error", (event) => {
        setOperationHint({ text: t(event.payload) });
      });
      const hoverToggleListener = listen<boolean>("drawing-hover-edit-toggled", (event) => {
        setOperationHint({ text: t(event.payload ? "Object editing enabled (Alt)" : "Object editing disabled (Alt)") });
      });
      const widthListener = listen<{ width: number }>("drawing-width-changed", (event) => {
        setWidth(event.payload.width);
      });
      const colorListener = listen<string>("drawing-color-changed", (event) => {
        setColor(event.payload);
      });
      const selectionListener = listen<DrawingSelectionPayload>(
        "drawing-selection-changed",
        (event) => setSelectionState(event.payload),
      );
      const nativeCloseListener = listen("native-drawing-close", () => {
        void invoke("close_screen_drawing");
      });
      const toolbarSettingsListener = listenForUpdates<DrawingToolbarStore>(
        DRAWING_TOOLBAR_STORE,
        useDrawingToolbar.setState,
      );
      return () => {
        observer.disconnect();
        window.removeEventListener("resize", onWindowResize);
        window.clearTimeout(verifyTimer);
        void resizeRequestListener.then((unlisten) => unlisten());
        void radialSnipListener.then((unlisten) => unlisten());
        void scaleListener.then((unlisten) => unlisten());
        void historyListener.then((unlisten) => unlisten());
        void hintListener.then((unlisten) => unlisten());
        void zoomErrorListener.then((unlisten) => unlisten());
        void hoverToggleListener.then((unlisten) => unlisten());
        void widthListener.then((unlisten) => unlisten());
        void colorListener.then((unlisten) => unlisten());
        void selectionListener.then((unlisten) => unlisten());
        void nativeCloseListener.then((unlisten) => unlisten());
        void toolbarSettingsListener.then((unlisten) => unlisten());
      };
    }

    window.setTimeout(resizeCanvas, 100);
    window.addEventListener("resize", resizeCanvas);
    // Start in the toolbar's current tool / color / width.
    void invoke<{ tool: Tool; color: string; width: number; numberRounded: boolean; numberLabel: number; extra: number[]; textOutline: string | null; radial: { tools: string[]; rightClick: boolean; style: string; colors: string[] } }>("mac_drawing_state")
      .then((initial) => {
        setRadialConfig(initial.radial);
        void invoke<[number, number] | null>("mac_drawing_radial_pending", { index: canvasIndex })
          .then((pending) => { if (pending) setRadial({ x: pending[0], y: pending[1] }); })
          .catch(console.error);
        extraStylesRef.current = initial.extra;
        textOutlineRef.current = initial.textOutline;
        numberLookRef.current = { rounded: initial.numberRounded, label: initial.numberLabel };
        setTool(initial.tool);
        if (initial.color) setColor(initial.color);
        if (initial.width > 0) setWidth(initial.width);
      })
      .catch(console.error);
    const historyListener = listen<{ canUndo: boolean; canRedo: boolean }>("drawing-history", (event) => {
      setCanUndo(event.payload.canUndo);
      setCanRedo(event.payload.canRedo);
    });
    const commandListener = listen<DrawingCommand>("drawing-command", (event) => {
      const command = event.payload;
      if (command.type === "tool") {
        finishTextEditor(true);
        cancelArmed();
        dragRef.current = null;
        clearSelection();
        redraw();
        setTool(command.value);
        if (command.value === "mosaic") void loadMosaicSource();
      }
      if (command.type === "color") {
        setColor(command.value);
        // With objects selected, the color applies to them.
        if (selectedRef.current.length > 0) {
          const items: { index: number; from: string; to: string }[] = [];
          selectedRef.current.forEach((index) => {
            const drawing = drawingsRef.current[index];
            if (drawing && drawing.color !== command.value) {
              items.push({ index, from: drawing.color, to: command.value });
              drawing.color = command.value;
            }
          });
          if (items.length > 0) notifyHistory({ kind: "recolor", items });
          reportSelection();
          redraw();
        }
      }
      if (command.type === "width") setWidth(command.value);
      if (command.type === "textOutline") textOutlineRef.current = command.value;
      if (command.type === "radialConfig") setRadialConfig(command);
      if (command.type === "radialOpen") { finishTextEditor(true); setRadial({ x: command.x, y: command.y }); }
      if (command.type === "radialClose") setRadial(null);
      if (command.type === "extraStyles") extraStylesRef.current = command.values;
      if (command.type === "numberStyle") numberLookRef.current = { rounded: command.rounded, label: command.label };
      const resetAll = () => {
        updateTextEditor(null);
        drawingsRef.current = [];
        histRef.current = [];
        redoActRef.current = [];
        selectedRef.current = [];
        activeRef.current = null;
        dragRef.current = null;
        nextNumberRef.current = 1;
      };
      if (command.type === "clear") {
        resetAll();
        reportSelection();
        redraw();
      }
      if (command.type === "deselect") {
        selectedRef.current = [];
        redraw();
      }
      if (command.type === "deleteSelection") {
        const indices = [...selectedRef.current].sort((a, b) => a - b);
        const items = indices.filter((index) => drawingsRef.current[index]).map((index) => ({ index, drawing: drawingsRef.current[index] }));
        if (items.length > 0) {
          const doomed = new Set(indices);
          drawingsRef.current = drawingsRef.current.filter((_, index) => !doomed.has(index));
          selectedRef.current = [];
          notifyHistory({ kind: "delete", items });
          reportSelection();
          redraw();
        }
      }
      if (command.type === "undo") {
        const action = histRef.current.pop();
        if (action) {
          if (action.kind === "add") {
            const drawing = drawingsRef.current.pop();
            redoActRef.current.push({ kind: "add", drawing });
          } else if (action.kind === "delete") {
            action.items.forEach((item) => drawingsRef.current.splice(item.index, 0, item.drawing));
            redoActRef.current.push(action);
          } else if (action.kind === "move") {
            action.indices.forEach((index) => {
              const drawing = drawingsRef.current[index];
              if (drawing) forEachPoint(drawing, (point) => { point.x -= action.dx; point.y -= action.dy; });
            });
            redoActRef.current.push(action);
          } else if (action.kind === "resize") {
            action.indices.forEach((index, order) => { const drawing = drawingsRef.current[index]; if (drawing) applySnapshot(drawing, action.before[order]); });
            redoActRef.current.push(action);
          } else if (action.kind === "value") {
            const drawing = drawingsRef.current[action.index];
            if (drawing && drawing.tool === "number") drawing.value = action.from;
            redoActRef.current.push(action);
          } else {
            action.items.forEach((item) => { const drawing = drawingsRef.current[item.index]; if (drawing) drawing.color = item.from; });
            redoActRef.current.push(action);
          }
          selectedRef.current = [];
          reportSelection();
        }
        redraw();
      }
      if (command.type === "redo") {
        const action = redoActRef.current.pop();
        if (action) {
          if (action.kind === "add") {
            if (action.drawing) drawingsRef.current.push(action.drawing);
            histRef.current.push({ kind: "add" });
          } else if (action.kind === "delete") {
            const doomed = new Set(action.items.map((item) => item.index));
            drawingsRef.current = drawingsRef.current.filter((_, index) => !doomed.has(index));
            histRef.current.push(action);
          } else if (action.kind === "move") {
            action.indices.forEach((index) => {
              const drawing = drawingsRef.current[index];
              if (drawing) forEachPoint(drawing, (point) => { point.x += action.dx; point.y += action.dy; });
            });
            histRef.current.push(action);
          } else if (action.kind === "resize") {
            action.indices.forEach((index, order) => { const drawing = drawingsRef.current[index]; if (drawing) applySnapshot(drawing, action.after[order]); });
            histRef.current.push(action);
          } else if (action.kind === "value") {
            const drawing = drawingsRef.current[action.index];
            if (drawing && drawing.tool === "number") drawing.value = action.to;
            histRef.current.push(action);
          } else {
            action.items.forEach((item) => { const drawing = drawingsRef.current[item.index]; if (drawing) drawing.color = item.to; });
            histRef.current.push(action);
          }
          selectedRef.current = [];
          reportSelection();
        }
        redraw();
      }
      if (command.type === "zoomPointer") {
        const lens = lensRef.current;
        if (lens) {
          lens.px = Math.min(Math.max(0, command.x), window.innerWidth);
          lens.py = Math.min(Math.max(0, command.y), window.innerHeight);
          redraw();
          return;
        }
        const zoom = zoomRef.current;
        if (zoom && toolRef.current !== "pointer") {
          zoom.px = Math.min(Math.max(0, command.x), window.innerWidth);
          zoom.py = Math.min(Math.max(0, command.y), window.innerHeight);
        }
        return;
      }
      if (command.type === "zoom") {
        // Whatever shape was running, a new zoom command ends it (the shape setting may have changed meanwhile).
        zoomGenRef.current += 1;
        window.clearInterval(zoomTimerRef.current);
        zoomRef.current = null;
        lensRef.current = null;
      }
      if (command.type === "zoom" && command.lens) {
        if (command.enabled) {
          const generation = zoomGenRef.current;
          const shape = command.lens;
          void (async () => {
            try {
              const buffer = await invoke<ArrayBuffer>("mac_drawing_capture_screen", { index: canvasIndex, hideToolbar: true });
              const bitmap = await createImageBitmap(new Blob([buffer], { type: "image/png" }));
              if (generation !== zoomGenRef.current) return;
              lensRef.current = { bitmap, level: 2.5, shape, px: window.innerWidth / 2, py: window.innerHeight / 2, badgeUntil: 0 };
              redraw();
            } catch (error) {
              console.error(error);
              void invoke("drawing_set_zoom", { enabled: false }).catch(console.error);
            }
          })();
        } else {
          lensRef.current = null;
          redraw();
        }
        return;
      }
      if (command.type === "zoom") {
        if (command.enabled) {
          const generation = zoomGenRef.current;
          finishTextEditor(true);
          void (async () => {
            try {
              const buffer = await invoke<ArrayBuffer>("mac_drawing_capture_screen", { index: canvasIndex, hideToolbar: true });
              const bitmap = await createImageBitmap(new Blob([buffer], { type: "image/png" }));
              const mx = window.innerWidth / 2;
              const my = window.innerHeight / 2;
              if (generation !== zoomGenRef.current) return;
              zoomRef.current = { bitmap, level: 2, ox: mx - mx / 2, oy: my - my / 2, px: mx, py: my, base: drawingsRef.current.length };
              // With a drawing tool the view stays put and pans when the cursor nears a screen edge.
              window.clearInterval(zoomTimerRef.current);
              zoomTimerRef.current = window.setInterval(() => {
                const zoom = zoomRef.current;
                if (!zoom || toolRef.current === "pointer") return;
                const w = window.innerWidth;
                const h = window.innerHeight;
                const edge = 90;
                const fx = zoom.px < edge ? -(edge - zoom.px) / edge : zoom.px > w - edge ? (zoom.px - (w - edge)) / edge : 0;
                const fy = zoom.py < edge ? -(edge - zoom.py) / edge : zoom.py > h - edge ? (zoom.py - (h - edge)) / edge : 0;
                if (fx === 0 && fy === 0) return;
                const nx = Math.min(Math.max(0, zoom.ox + (fx * 22) / zoom.level), w - w / zoom.level);
                const ny = Math.min(Math.max(0, zoom.oy + (fy * 22) / zoom.level), h - h / zoom.level);
                if (nx === zoom.ox && ny === zoom.oy) return;
                zoom.ox = nx;
                zoom.oy = ny;
                if (activeRef.current || dragRef.current) applyMoveRef.current({ x: zoom.ox + zoom.px / zoom.level, y: zoom.oy + zoom.py / zoom.level });
                else redraw();
              }, 16);
              redraw();
            } catch (error) {
              console.error(error);
              void invoke("drawing_set_zoom", { enabled: false }).catch(console.error);
            }
          })();
        } else {
          window.clearInterval(zoomTimerRef.current);
          zoomRef.current = null;
          redraw();
        }
      }
      if (command.type === "collect") {
        void (async () => {
          let background: string | null = null;
          const bitmap = backgroundRef.current;
          if (bitmap) {
            const scratch = document.createElement("canvas");
            scratch.width = bitmap.width;
            scratch.height = bitmap.height;
            scratch.getContext("2d")?.drawImage(bitmap, 0, 0);
            background = scratch.toDataURL("image/png").split(",")[1] ?? null;
          }
          const drawings = JSON.stringify(drawingsRef.current, (key, value) => (key === "source" ? undefined : value));
          await invoke("mac_drawing_collect_result", {
            index: canvasIndex,
            data: JSON.stringify({ width: window.innerWidth, height: window.innerHeight, background, drawings: JSON.parse(drawings) }),
          }).catch(console.error);
        })();
      }
      if (command.type === "closeOpened") {
        resetAll();
        backgroundRef.current = null;
        mosaicSourceRef.current = null;
        reportSelection();
        redraw();
      }
      if (command.type === "loadJson") {
        void (async () => {
          resetAll();
          backgroundRef.current = null;
          mosaicSourceRef.current = null;
          if (command.hasImage) {
            try {
              const buffer = await invoke<ArrayBuffer>("mac_drawing_loaded_image", { index: canvasIndex });
              const bitmap = await createImageBitmap(new Blob([buffer], { type: "image/png" }));
              backgroundRef.current = bitmap;
              mosaicSourceRef.current = { bitmap, scale: bitmap.width / Math.max(1, window.innerWidth) };
            } catch (error) {
              console.error(error);
            }
          }
          const sx = window.innerWidth / Math.max(1, command.width);
          const sy = window.innerHeight / Math.max(1, command.height);
          const loaded = command.drawings;
          loaded.forEach((drawing) => {
            if (Math.abs(sx - 1) > 0.001 || Math.abs(sy - 1) > 0.001) forEachPoint(drawing, (point) => { point.x *= sx; point.y *= sy; });
            if (drawing.tool === "mosaic" && mosaicSourceRef.current) drawing.style = { ...drawing.style, source: mosaicSourceRef.current };
          });
          drawingsRef.current = loaded;
          nextNumberRef.current = loaded.reduce((max, drawing) => (drawing.tool === "number" ? Math.max(max, drawing.value) : max), 0) + 1;
          redraw();
        })();
      }
    });
    const closeListener = listen("drawing-close-request", () => {
      void invoke("close_screen_drawing");
    });
    let altPending = false;
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === "Alt" && altPending) {
        altPending = false;
        // Tapping Alt toggles object editing while a drawing tool is active.
        hoverEditRef.current = !hoverEditRef.current;
        if (!hoverEditRef.current) { dragRef.current = null; clearSelection(); redraw(); }
        void emit("drawing-hover-edit-toggled", hoverEditRef.current);
      }
    };
    const onPointerAny = () => { altPending = false; };
    const onShift = (event: KeyboardEvent) => { shiftHeldRef.current = event.shiftKey; };
    window.addEventListener("keydown", onShift);
    window.addEventListener("keyup", onShift);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Alt") { if (!event.repeat) altPending = true; }
      else altPending = false;
      if (event.key === "Delete" && !(event.target instanceof HTMLInputElement) && !zoomRef.current) {
        event.preventDefault();
        void invoke("mac_drawing_delete").catch(console.error);
      }
      // Number keys / T pick a tool (not in the pointer tool, while typing text or dragging, or with modifiers).
      if (
        !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey && !event.repeat && !activeRef.current && !dragRef.current &&
        toolRef.current !== "pointer" && !textEditorRef.current && !(event.target instanceof HTMLInputElement) &&
        !(event.target instanceof HTMLTextAreaElement)
      ) {
        const picked = hotkeyItemForCode(event.code, useDrawingToolbar.getState().items);
        if (picked === "snip") {
          event.preventDefault();
          // The toolbar page starts the screenshot (same event as the circular menu).
          void emit("drawing-radial-snip");
        } else if (picked && picked !== toolRef.current) {
          event.preventDefault();
          void invoke("drawing_set_tool", { tool: picked }).catch(console.error);
        }
      }
      if (event.code === "Escape" && (zoomRef.current || lensRef.current)) {
        void invoke("drawing_set_zoom", { enabled: false }).catch(console.error);
      }
      if (event.code === "Escape" && radialRef.current) {
        // This Esc only closes the circular menu, not the drawing mode.
        event.preventDefault();
        setRadial(null);
        void invoke("mac_drawing_radial_closed").catch(console.error);
        return;
      }
      if (shortcutMatchesEvent(event, drawingCloseShortcut)) {
        event.preventDefault();
        void invoke("close_screen_drawing");
      }
      if (shortcutMatchesEvent(event, drawingUndoShortcut)) {
        event.preventDefault();
        void invoke("drawing_undo").catch(console.error);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("pointerdown", onPointerAny, true);
    return () => {
      window.removeEventListener("resize", resizeCanvas);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("keydown", onShift);
      window.removeEventListener("keyup", onShift);
      window.removeEventListener("pointerdown", onPointerAny, true);
      void commandListener.then((unlisten) => unlisten());
      void historyListener.then((unlisten) => unlisten());
      void closeListener.then((unlisten) => unlisten());
    };
  }, [canvasIndex, cancelArmed, clearSelection, drawingCloseShortcut, drawingUndoShortcut, finishTextEditor, isToolbar, notifyHistory, redraw, reportSelection, resizeCanvas, updateTextEditor]);

  const splitPath = (path: string) => {
    const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
    return { dir: cut >= 0 ? path.slice(0, cut) : "", name: path.slice(cut + 1) };
  };
  const saveScreen = async (kind: "png" | "json") => {
    try {
      const dir = useDrawingToolbar.getState().saveDir || null;
      // Saves the screen that has drawings; with drawings on several screens, ask first.
      const drawnScreens = await invoke<number>("drawing_export_monitor_count").catch(() => 0);
      const allDrawn = drawnScreens >= 2 && await ask(
        t("Drawings are on {count} screens. Capture all of them? Each screen is saved as its own file.").replace("{count}", String(drawnScreens)),
        { title: t("Save screen"), kind: "info", okLabel: t("Capture all screens"), cancelLabel: t("Only the toolbar's screen") },
      );
      const result = await invoke<{ path: string; paths?: string[]; closed: boolean }>("drawing_export", { kind, dir, allDrawn });
      const paths = result.paths?.length ? result.paths : [result.path];
      const { dir: folder } = splitPath(paths[0]);
      if (result.closed) {
        // The opened JSON was overwritten and closed: back to normal desktop use.
        setTool("pointer");
        void invoke("drawing_set_tool", { tool: "pointer" });
      }
      const lines = [`${t("Folder")}: ${folder}`, ...paths.map((path) => `${t("File")}: ${splitPath(path).name}`)];
      if (result.closed) lines.push("", t("The original file was overwritten and closed. You are back to normal desktop use."));
      if (!useDrawingToolbar.getState().showSaveDialog) {
        // "Don't show again": just save, with a short hint instead of the dialog.
        setOperationHint({ text: `${t("Saved")}: ${splitPath(paths[0]).name}` });
        return;
      }
      const answer = await invoke<{ ok: boolean; checked: boolean }>("confirm_dialog", {
        title: t("Saved successfully"),
        message: lines.join("\n"),
        checkbox: t("Don't show this again"),
        okLabel: t("Open Folder"),
        cancelLabel: t("Close"),
      });
      if (answer.checked) {
        useDrawingToolbar.getState().setShowSaveDialog(false);
        void emit("save-dialog-pref", false);
      }
      const openFolder = answer.ok;
      if (openFolder) await invoke("reveal_in_explorer", { path: paths[0] });
    } catch (error) {
      console.error(error);
      setOperationHint({ text: t(String(error)) });
    }
  };
  const openJson = async () => {
    try {
      const defaultPath = await invoke<string>("drawing_export_dir", {
        dir: useDrawingToolbar.getState().saveDir || null,
      }).catch(() => undefined);
      const selected = await openFileDialog({
        multiple: false,
        defaultPath,
        filters: [{ name: "Keyviz JSON", extensions: ["json"] }],
      });
      if (typeof selected !== "string") return;
      await invoke("drawing_import", { path: selected });
      // Select tool: edit objects directly, and Esc closes the session.
      setTool("select");
      await invoke("drawing_set_tool", { tool: "select" });
      await message(
        `${splitPath(selected).name}

${t("1. JSON file opened. Use the Select tool to move, resize or recolor objects, or press Delete to remove them.\n2. When finished, press Save as JSON: it overwrites the original file and closes it.\n3. To leave without saving, press Esc.")}`,
        { title: t("Opened successfully"), kind: "info", okLabel: t("OK") },
      );
    } catch (error) {
      console.error(error);
      setOperationHint({ text: t(String(error)) });
    }
  };

  const zoomShape = useDrawingToolbar((state) => state.zoomShape);
  const chooseZoomShape = (next: "full" | "circle" | "rounded") => {
    if (next === zoomShape) return;
    useDrawingToolbar.getState().setZoomShape(next);
    void (async () => {
      await invoke("set_zoom_lens_shape", { shape: next === "circle" ? 1 : next === "rounded" ? 2 : 0 }).catch(console.error);
      // A running magnifier restarts at once so the new shape applies without leaving it first.
      if (zoomActive) {
        await invoke("drawing_set_zoom", { enabled: false }).catch(console.error);
        await new Promise((resolve) => window.setTimeout(resolve, 250));
        await invoke("drawing_set_zoom", { enabled: true }).catch(console.error);
      }
    })();
  };

  const toggleZoom = () => {
    void invoke("drawing_set_zoom", { enabled: null }).catch((error) => {
      console.error(error);
      setOperationHint({ text: t(String(error)) });
    });
  };

  const startSnip = () => {
    void invoke("snip_start", {
      dir: useDrawingToolbar.getState().saveDir || null,
      history: useDrawingToolbar.getState().snipHistory,
    }).catch((error) => {
      console.error(error);
      setOperationHint({ text: t(String(error)) });
    });
  };

  startSnipRef.current = startSnip;

  const sendCommand = async (command: DrawingCommand) => {
    if (command.type === "tool") {
      // Live zoom keeps every tool usable; the native side leaves a frozen-snapshot zoom itself.
      await invoke("drawing_set_tool", { tool: command.value }).catch((error) => {
        console.error(error);
        setOperationHint({ text: t("Wait for settings to finish opening") });
      });
      return;
    }
    if (command.type === "color") {
      setColor(command.value);
      await invoke("drawing_set_color", { color: command.value });
      return;
    }
    if (command.type === "width") {
      setWidth(command.value);
      await invoke("drawing_set_width", { width: command.value });
      return;
    }
    if (command.type === "clear") {
      await invoke("drawing_clear");
      return;
    }
    if (command.type === "undo") {
      await invoke("drawing_undo");
      return;
    }
    if (command.type === "redo") {
      await invoke("drawing_redo");
      return;
    }
    if (command.type === "group") {
      await invoke("drawing_toggle_group");
    }
  };

  useEffect(() => {
    if (!isToolbar || tool === "pointer") return;
    const activeTool = toolbarItems.find((item) => item.id === tool);
    if (activeTool?.visible !== false) return;
    setTool("pointer");
    void invoke("drawing_set_tool", { tool: "pointer" });
  }, [isToolbar, tool, toolbarItems]);

  const adjustNumber = (delta: number) => {
    if (!numberUi) return;
    const drawing = drawingsRef.current[numberUi.index];
    if (!drawing || drawing.tool !== "number") return;
    const next = Math.max(1, drawing.value + delta);
    if (next === drawing.value) return;
    notifyHistory({ kind: "value", index: numberUi.index, from: drawing.value, to: next });
    drawing.value = next;
    redraw();
  };

  /** Mouse wheel over a selection: grow / shrink the selected objects around their center. */
  const scaleSelection = (up: boolean) => {
    const indices = [...selectedRef.current];
    const list = indices.map((index) => drawingsRef.current[index]);
    if (list.some((item) => !item)) return;
    if (!wheelRef.current) wheelRef.current = { indices, before: list.map(takeSnapshot), timer: 0 };
    window.clearTimeout(wheelRef.current.timer);
    const factor = up ? 1.06 : 1 / 1.06;
    const boxes = list.map(drawingBounds);
    const cx = (Math.min(...boxes.map((b) => b.x1)) + Math.max(...boxes.map((b) => b.x2))) / 2;
    const cy = (Math.min(...boxes.map((b) => b.y1)) + Math.max(...boxes.map((b) => b.y2))) / 2;
    list.forEach((drawing) => {
      scaleDrawing(drawing, takeSnapshot(drawing), cx, cy, factor, factor, factor);
    });
    redraw();
    wheelRef.current.timer = window.setTimeout(() => {
      const gesture = wheelRef.current;
      wheelRef.current = null;
      if (!gesture) return;
      const after = gesture.indices.map((index) => takeSnapshot(drawingsRef.current[index]));
      notifyHistory({ kind: "resize", indices: gesture.indices, before: gesture.before, after });
    }, 400);
  };

  const onPointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    if (tool === "pointer") return;
    if (zoomRef.current && (tool === "select" || tool === "text" || hoverEditRef.current)) return;
    const zoomNow = zoomRef.current;
    const worldPoint = (): Point => (zoomNow ? { x: zoomNow.ox + event.clientX / zoomNow.level, y: zoomNow.oy + event.clientY / zoomNow.level } : { x: event.clientX, y: event.clientY });
    if (tool === "select" || (hoverEditRef.current && !armedRef.current)) {
      // Object editing: click an object to select / move it, drag on empty space for a box selection.
      const here = { x: event.clientX, y: event.clientY };
      const selectedList = selectedRef.current.map((index) => drawingsRef.current[index]).filter(Boolean);
      if (selectedList.length > 0) {
        const oriented = orientedOf(selectedList);
        const u = oriented ? oriented.b : unionBounds(selectedList);
        const local = oriented ? turnPoint(here, oriented.p, -oriented.rot) : here;
        const knob = rotateKnob(u);
        if (Math.hypot(local.x - knob.x, local.y - knob.y) <= 10) {
          event.currentTarget.setPointerCapture(event.pointerId);
          const center = oriented ? oriented.c : { x: (u.x1 + u.x2) / 2, y: (u.y1 + u.y2) / 2 };
          dragRef.current = { kind: "rotate", center, startAngle: Math.atan2(here.y - center.y, here.x - center.x), before: selectedList.map(takeSnapshot), angle: 0 };
          return;
        }
        const handle = selectionHandles(u).find((h) => Math.abs(h.x - local.x) <= 7 && Math.abs(h.y - local.y) <= 7);
        if (handle) {
          event.currentTarget.setPointerCapture(event.pointerId);
          dragRef.current = { kind: "resize", handle, before: selectedList.map(takeSnapshot), scaleX: 1, scaleY: 1, oriented: oriented ? { p: oriented.p, rot: oriented.rot, flat: oriented.flat ? selectedList.map((d) => { const snap = takeSnapshot(d); snap.points = snap.points.map((q) => turnPoint(q, oriented.p, -oriented.rot)); return snap; }) : undefined } : undefined };
          return;
        }
      }
      let hit = -1;
      for (let i = drawingsRef.current.length - 1; i >= 0; i -= 1) {
        if (hitDrawing(drawingsRef.current[i], here)) { hit = i; break; }
      }
      if (hit >= 0) {
        if (!selectedRef.current.includes(hit)) {
          selectedRef.current = event.shiftKey ? [...selectedRef.current, hit] : [hit];
        }
        reportSelection();
        event.currentTarget.setPointerCapture(event.pointerId);
        dragRef.current = { kind: "move", last: here, dx: 0, dy: 0 };
        redraw();
        return;
      }
      clearSelection();
      if (tool === "select") {
        event.currentTarget.setPointerCapture(event.pointerId);
        dragRef.current = { kind: "box", start: here, end: here };
        redraw();
        return;
      }
      redraw();
    }
    // Only these tools exist on the web canvas (macOS); the rest are Windows-only for now.
    if (!["pen", "eraser", "line", "arrow", "rectangle", "ellipse", "text", "number", "check-mark", "cross-mark", "ruler", "protractor", "mosaic"].includes(tool)) return;
    const extra = extraStylesRef.current;
    const point = worldPoint();
    if (tool === "mosaic" && !mosaicSourceRef.current) {
      void loadMosaicSource();
      return;
    }
    if (tool === "ruler") {
      // First click: start; move the mouse (no button needed); second click: finish.
      if (armedRef.current === "ruler" && activeRef.current && "end" in activeRef.current) {
        const active = activeRef.current;
        if (Math.hypot(active.end.x - active.start.x, active.end.y - active.start.y) >= 8) {
          drawingsRef.current.push(active);
          armedRef.current = null;
          activeRef.current = null;
          redraw();
          notifyHistory();
          void invoke("activate_drawing_toolbar");
        }
        return;
      }
      armedRef.current = "ruler";
      activeRef.current = { tool: "ruler", start: point, end: point, color, width, style: { unit: extra[3], fill: extra[5] === 1 } };
      return;
    }
    if (tool === "protractor") {
      drawingsRef.current.push({ tool: "protractor", start: point, end: point, color, width, style: { fill: extra[5] === 1 } });
      redraw();
      notifyHistory();
      void invoke("activate_drawing_toolbar");
      return;
    }
    if (tool === "arrow" && extra[0] === 3) {
      // Polyline arrow: every click adds a node; a second click on the last node (or a double click) ends it.
      const dash = extra[1] === 1;
      if (armedRef.current === "poly" && activeRef.current && activeRef.current.tool === "poly") {
        const active = activeRef.current;
        const committed = active.points.slice(0, -1);
        const lastNode = committed[committed.length - 1];
        if (event.detail >= 2 || Math.hypot(point.x - lastNode.x, point.y - lastNode.y) < 10) {
          if (committed.length >= 2) {
            drawingsRef.current.push({ ...active, points: committed });
            notifyHistory();
          }
          armedRef.current = null;
          activeRef.current = null;
          redraw();
          void invoke("activate_drawing_toolbar");
          return;
        }
        active.points = [...committed, point, point];
        redraw();
        return;
      }
      armedRef.current = "poly";
      activeRef.current = { tool: "poly", points: [point, point], color, width, dash };
      return;
    }
    const start = worldPoint();
    if (tool === "text") {
      finishTextEditor(true);
      updateTextEditor({ start, value: "", color, width });
      return;
    }
    if (tool === "number") {
      drawingsRef.current.push({
        tool: "number",
        center: start,
        value: nextNumberRef.current,
        color,
        width,
        rounded: numberLookRef.current.rounded,
        label: numberLookRef.current.label,
      });
      nextNumberRef.current += 1;
      redraw();
      notifyHistory();
      void invoke("activate_drawing_toolbar");
      return;
    }
    if (tool === "check-mark" || tool === "cross-mark") {
      const radius = 14 + width * 2;
      drawingsRef.current.push({
        tool,
        start: { x: start.x - radius, y: start.y - radius },
        end: { x: start.x + radius, y: start.y + radius },
        color,
        width,
      });
      redraw();
      notifyHistory();
      void invoke("activate_drawing_toolbar");
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    const [arrowKind, arrowDash, lineBits, , shapeDash] = extraStylesRef.current;
    const style: ShapeStyle | undefined =
      tool === "arrow" ? { arrow: arrowKind, dash: arrowDash === 1 }
        : tool === "line" ? { measure: (lineBits & 1) === 1, dash: (lineBits & 2) === 2 }
          : tool === "rectangle" || tool === "ellipse" ? { dash: shapeDash === 1 }
            : tool === "mosaic" ? { source: mosaicSourceRef.current ?? undefined }
              : undefined;
    activeRef.current =
      tool === "pen" || tool === "eraser"
        ? { tool, points: [start], color, width }
        : { tool, start, end: start, color, width, style };
  };

  const onContextMenu = (event: React.MouseEvent<HTMLCanvasElement>) => {
    event.preventDefault();
    if (!radialConfig.rightClick || tool === "pointer") return;
    finishTextEditor(true);
    setRadial({ x: event.clientX, y: event.clientY });
  };

  /** Mouse wheel on the canvas changes the line width (like the Windows overlay). */
  const onWheel = (event: React.WheelEvent<HTMLCanvasElement>) => {
    const lens = lensRef.current;
    if (lens) {
      lens.level = Math.min(10, Math.max(1, lens.level + (event.deltaY < 0 ? 0.25 : -0.25)));
      lens.badgeUntil = Date.now() + 3000;
      window.clearTimeout(lensBadgeTimerRef.current);
      lensBadgeTimerRef.current = window.setTimeout(() => redraw(), 3050);
      redraw();
      return;
    }
    const zoom = zoomRef.current;
    if (zoom) {
      // 1x is the screen as it is; the point under the cursor stays under the cursor.
      const w = window.innerWidth;
      const h = window.innerHeight;
      const worldX = zoom.ox + event.clientX / zoom.level;
      const worldY = zoom.oy + event.clientY / zoom.level;
      zoom.level = Math.min(10, Math.max(1, zoom.level + (event.deltaY < 0 ? 0.25 : -0.25)));
      zoom.ox = Math.min(Math.max(0, worldX - event.clientX / zoom.level), w - w / zoom.level);
      zoom.oy = Math.min(Math.max(0, worldY - event.clientY / zoom.level), h - h / zoom.level);
      redraw();
      return;
    }
    if (selectedRef.current.length > 0 && (tool === "select" || hoverEditRef.current)) {
      scaleSelection(event.deltaY < 0);
      return;
    }
    if (tool === "pointer" || tool === "select") return;
    const next = Math.min(maxWidth, Math.max(minWidth, width + (event.deltaY < 0 ? 1 : -1)));
    if (next === width) return;
    setWidth(next);
    void invoke("drawing_set_width", { width: next }).catch(console.error);
  };

  const onPointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    let point = { x: event.clientX, y: event.clientY };
    if (lensRef.current) {
      lensRef.current.px = point.x;
      lensRef.current.py = point.y;
      redraw();
    }
    const zoom = zoomRef.current;
    if (zoom) {
      zoom.px = point.x;
      zoom.py = point.y;
      if (tool === "pointer") {
        // Following the mouse: the point under the cursor stays under the cursor.
        zoom.ox = zoom.px - zoom.px / zoom.level;
        zoom.oy = zoom.py - zoom.py / zoom.level;
        redraw();
        return;
      }
      point = { x: zoom.ox + zoom.px / zoom.level, y: zoom.oy + zoom.py / zoom.level };
    }
    applyMove(point);
  };

  const applyMove = (point: Point) => {
    const drag = dragRef.current;
    if (drag) {
      if (drag.kind === "rotate") {
        let angle = Math.atan2(point.y - drag.center.y, point.x - drag.center.x) - drag.startAngle;
        // Hold Shift to turn in 15 degree steps.
        if (shiftHeldRef.current) angle = Math.round(angle / (Math.PI / 12)) * (Math.PI / 12);
        drag.angle = angle;
        selectedRef.current.forEach((index, order) => {
          const drawing = drawingsRef.current[index];
          const saved = drag.before[order];
          if (drawing && saved) rotateDrawing(drawing, saved, drag.center, angle);
        });
      } else if (drag.kind === "resize") {
        const h = drag.handle;
        const tx = h.x - h.ax;
        const ty = h.y - h.ay;
        const lp = drag.oriented ? turnPoint(point, drag.oriented.p, -drag.oriented.rot) : point;
        let sx = h.sx && Math.abs(tx) > 1 ? (lp.x - h.ax) / tx : 1;
        let sy = h.sy && Math.abs(ty) > 1 ? (lp.y - h.ay) / ty : 1;
        sx = Math.max(0.05, sx);
        sy = Math.max(0.05, sy);
        if (h.sx && h.sy) sx = sy = Math.max(sx, sy);
        drag.scaleX = sx;
        drag.scaleY = sy;
        const factor = h.sx && h.sy ? sx : h.sx ? sx : sy;
        selectedRef.current.forEach((index, order) => {
          const drawing = drawingsRef.current[index];
          const saved = drag.before[order];
          if (!drawing || !saved) return;
          if (drag.oriented?.flat) {
            // Baked points: scale the unturned copy, then turn it back about the same pivot.
            const flatSaved = drag.oriented.flat[order];
            const { p: pv, rot: r } = drag.oriented;
            scaleDrawing(drawing, flatSaved, h.ax, h.ay, sx, sy, factor);
            forEachPoint(drawing, (q) => { const t = turnPoint(q, pv, r); q.x = t.x; q.y = t.y; });
            return;
          }
          scaleDrawing(drawing, saved, h.ax, h.ay, sx, sy, factor);
          if (drag.oriented) {
            // Keep the fixed handle where it was on screen although the turning center moved.
            const { p: c, rot } = drag.oriented;
            const anchor = { x: h.ax, y: h.ay };
            const want = turnPoint(anchor, c, rot);
            const next = rotationCenter(drawing);
            const got = turnPoint(anchor, next, rot);
            const fx = want.x - got.x;
            const fy = want.y - got.y;
            forEachPoint(drawing, (p) => { p.x += fx; p.y += fy; });
          }
        });
      } else if (drag.kind === "move") {
        const dx = point.x - drag.last.x;
        const dy = point.y - drag.last.y;
        selectedRef.current.forEach((index) => {
          const drawing = drawingsRef.current[index];
          if (drawing) forEachPoint(drawing, (p) => { p.x += dx; p.y += dy; });
        });
        drag.last = point;
        drag.dx += dx;
        drag.dy += dy;
      } else {
        drag.end = point;
      }
      redraw();
      return;
    }
    if (!activeRef.current) return;
    if (armedRef.current === "poly" && activeRef.current.tool === "poly") {
      activeRef.current.points[activeRef.current.points.length - 1] = point;
      redraw();
      return;
    }
    if (armedRef.current === "ruler" && "end" in activeRef.current) {
      activeRef.current.end = point;
      redraw();
      return;
    }
    if ("points" in activeRef.current) activeRef.current.points.push(point);
    else if ("end" in activeRef.current) activeRef.current.end = point;
    redraw();
  };

  applyMoveRef.current = applyMove;
  toolRef.current = tool;

  const finishDrawing = (event: PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current;
    if (drag) {
      if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
      dragRef.current = null;
      if (drag.kind === "rotate") {
        const indices = [...selectedRef.current];
        const after = indices.map((index) => takeSnapshot(drawingsRef.current[index]));
        if (drag.angle !== 0) notifyHistory({ kind: "resize", indices, before: drag.before, after });
      } else if (drag.kind === "resize") {
        const indices = [...selectedRef.current];
        const after = indices.map((index) => takeSnapshot(drawingsRef.current[index]));
        if (drag.scaleX !== 1 || drag.scaleY !== 1) notifyHistory({ kind: "resize", indices, before: drag.before, after });
      } else if (drag.kind === "move") {
        if (drag.dx !== 0 || drag.dy !== 0) notifyHistory({ kind: "move", indices: [...selectedRef.current], dx: drag.dx, dy: drag.dy });
      } else {
        const x1 = Math.min(drag.start.x, drag.end.x);
        const x2 = Math.max(drag.start.x, drag.end.x);
        const y1 = Math.min(drag.start.y, drag.end.y);
        const y2 = Math.max(drag.start.y, drag.end.y);
        const picked: number[] = [];
        drawingsRef.current.forEach((drawing, index) => {
          if (drawing.tool === "eraser") return;
          const b = drawingBounds(drawing);
          if (b.x1 < x2 && b.x2 > x1 && b.y1 < y2 && b.y2 > y1) picked.push(index);
        });
        selectedRef.current = picked;
        reportSelection();
      }
      redraw();
      void invoke("activate_drawing_toolbar");
      return;
    }
    if (!activeRef.current || armedRef.current) return;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    drawingsRef.current.push(activeRef.current);
    const wasMosaic = activeRef.current.tool === "mosaic";
    activeRef.current = null;
    redraw();
    notifyHistory();
    if (wasMosaic) {
      // The next mosaic should see the screen as it is now.
      mosaicSourceRef.current = null;
      void loadMosaicSource();
    }
    void invoke("activate_drawing_toolbar");
  };

  const onTextEditorKeyDown = (event: ReactKeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      finishTextEditor(true);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      finishTextEditor(false);
    }
  };

  if (!isToolbar) {
    return (
      <main className="drawing-root">
        <canvas
          ref={canvasRef}
          className={`drawing-canvas drawing-cursor-${tool}`}
          onPointerDown={onPointerDown}
          onWheel={onWheel}
          onContextMenu={onContextMenu}
          onPointerMove={onPointerMove}
          onPointerLeave={(event) => {
            // The pointer left through the screen edge (menu bar / Dock side): keep panning that way.
            const zoom = zoomRef.current;
            if (!zoom) return;
            zoom.px = Math.min(Math.max(event.clientX, 0), window.innerWidth);
            zoom.py = Math.min(Math.max(event.clientY, 0), window.innerHeight);
          }}
          onPointerUp={finishDrawing}
          onPointerCancel={finishDrawing}
        />
        {radial && (
          <RadialMenu
            x={radial.x}
            y={radial.y}
            tools={radialConfig.tools.filter((id): id is DrawingTool => id in DRAWING_TOOL_BY_ID)}
            colors={[radialConfig.colors[0] ?? DEFAULT_RADIAL_COLORS[0], radialConfig.colors[1] ?? DEFAULT_RADIAL_COLORS[1]]}
            style={radialConfig.style}
            activeTool={tool}
            canUndo={canUndo}
            canRedo={canRedo}
            onTool={(next) => {
              void invoke("drawing_set_tool", { tool: next }).finally(closeRadial);
            }}
            onColor={(next) => {
              setColor(next);
              void invoke("drawing_set_color", { color: next }).catch(console.error);
            }}
            onClear={() => {
              void invoke("drawing_clear").finally(closeRadial);
            }}
            onSnip={() => {
              closeRadial();
              void emit("drawing-radial-snip");
            }}
            onUndo={() => void invoke("drawing_undo").catch(console.error)}
            onRedo={() => void invoke("drawing_redo").catch(console.error)}
            onToggleToolbar={() => void invoke("toggle_drawing_toolbar_cmd").catch(console.error)}
            onToggleKeys={() => void invoke("toggle_key_display").catch(console.error)}
            onSettings={() => void invoke("open_settings_window").catch(console.error)}
            onClose={closeRadial}
          />
        )}
        {numberUi && (
          <div className="number-adjust" style={{ left: numberUi.x, top: numberUi.y }}>
            <button type="button" aria-label="-" onClick={() => adjustNumber(-1)}>−</button>
            <button type="button" aria-label="+" onClick={() => adjustNumber(1)}>+</button>
          </div>
        )}
        {textEditor && (
          <input
            ref={textInputRef}
            className="drawing-text-editor"
            value={textEditor.value}
            aria-label={t("Enter text")}
            style={{
              left: textEditor.start.x,
              top: textEditor.start.y,
              color: textEditor.color,
              fontSize: Math.max(18, textEditor.width * 4),
            }}
            onChange={(event) =>
              updateTextEditor({ ...textEditor, value: event.currentTarget.value })
            }
            onKeyDown={onTextEditorKeyDown}
            onPointerDown={(event) => event.stopPropagation()}
            onWheel={(event) => {
              event.preventDefault();
              const nextWidth = Math.min(
                45,
                Math.max(15, textEditor.width + (event.deltaY < 0 ? 1 : -1)),
              );
              setWidth(nextWidth);
              updateTextEditor({ ...textEditor, width: nextWidth });
            }}
          />
        )}
      </main>
    );
  }

  return (
    <DrawingToolbarView
      toolbarRef={toolbarRef}
      shellRef={shellRef}
      orientation={orientation}
      iconScale={TOOLBAR_ICON_SCALE[iconSize]}
      maxMain={monitorLogical ? toolbarLimit(orientation === "horizontal" ? monitorLogical.width : monitorLogical.height) : 0}
      morePanel={{ open: moreOpen, side: panelSide }}
      numberStyle={numberStyle}
      onNumberStyle={setNumberStyle}
      numberLabel={numberLabel}
      onNumberLabel={setNumberLabel}
      arrowStyle={arrowStyle}
      onArrowStyle={setArrowStyle}
      lineKind={lineKind}
      onLineKind={setLineKind}
      lineDash={lineDash}
      onLineDash={setLineDash}
      rulerUnit={rulerUnit}
      onRulerUnit={setRulerUnit}
      arrowDash={arrowDash}
      onArrowDash={setArrowDash}
      shapeDash={shapeDash}
      onShapeDash={setShapeDash}
      rulerBg={rulerBg}
      onRulerBg={setRulerBg}
      textOutline={textOutline}
      onTextOutline={setTextOutline}
      onToggleMore={() => void toggleMore()}
      onOverflowChange={(overflow) => { if (!overflow) setMoreOpen(false); }}
      toolbarItems={toolbarItems}
      radialStyle={radialStyle}
      tool={tool}
      width={width}
      minWidth={minWidth}
      maxWidth={maxWidth}
      canUndo={canUndo}
      canRedo={canRedo}
      closeShortcutLabel={closeShortcutLabel}
      undoShortcutLabel={undoShortcutLabel}
      selectionState={selectionState}
      operationHint={operationHint}
      probeMenu={probeMenu}
      probe={probe}
      keyDisplayEnabled={keyDisplayEnabled}
      colors={toolbarColors}
      color={selectionState.count > 0 ? selectionState.color ?? "" : color}
      zoomActive={zoomActive}
      zoomShortcutLabel={zoomShortcutLabel}
      zoomShape={zoomShape}
      onZoomShape={chooseZoomShape}
      onToggleZoom={toggleZoom}
      onSnip={startSnip}
      sendCommand={sendCommand}
      setProbeMenu={setProbeMenu}
      onDrag={() => void handleToolbarDrag()}
      onHide={() => void invoke("hide_drawing_toolbar").catch(console.error)}
      onClose={() => void invoke("close_screen_drawing")}
      onToggleKeyDisplay={() => {
        void invoke<boolean>("toggle_key_display")
          .then(setKeyDisplayEnabled)
          .catch((error) => console.error("Failed to toggle key display:", error));
      }}
      onSettings={() => void invoke("open_settings_window")}
      onSavePng={() => void saveScreen("png")}
      onSaveJson={() => void saveScreen("json")}
      onOpenJson={() => void openJson()}
      onRecover={() => {
        void invoke("drawing_recover").then(() => setOperationHint({ text: t("Display recovery requested") }))
          .catch(() => setOperationHint({ text: t("Display recovery failed") }));
      }}
    />
  );
}
