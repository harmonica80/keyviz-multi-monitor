import {
  TOOLBAR_ITEM_IDS,
  type DrawingTool,
  type ToolbarItemId,
} from "@/lib/drawing-tools";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createJSONStorage, persist } from "zustand/middleware";

import { createSyncedStore } from "./sync";
import { tauriStorage } from "./storage";
import { normalizeRadialRightClick } from "@/lib/radial-shortcut";
import { normalizeDrawingTheme, type DrawingThemeId } from "@/lib/drawing-themes";
import { DEFAULT_RADIAL_COLORS, DEFAULT_TOOLBAR_COLORS, normalizeRadialColors, normalizeToolbarColors } from "@/lib/radial-colors";

export const DRAWING_TOOLBAR_STORE = "drawing_toolbar_store";

export interface DrawingToolbarItem {
  id: ToolbarItemId;
  visible: boolean;
}

export type DrawingToolbarSide = "left" | "right" | "top" | "bottom";

/** Outline drawn around the glyphs of new text; white by default once enabled. */
export interface TextOutline {
  enabled: boolean;
  color: string;
}
export const DEFAULT_TEXT_OUTLINE: TextOutline = { enabled: false, color: "#000000" };
export const normalizeTextOutline = (value: unknown): TextOutline => {
  const raw = (value ?? {}) as Partial<TextOutline>;
  const color = typeof raw.color === "string" && /^#[0-9a-fA-F]{6}$/.test(raw.color)
    ? raw.color.toLowerCase()
    : DEFAULT_TEXT_OUTLINE.color;
  return { enabled: raw.enabled === true, color };
};

/** Look of the number marker: a circle or a rounded rectangle. */
export type NumberStyle = "circle" | "rounded";
export const normalizeNumberStyle = (value: unknown): NumberStyle =>
  value === "rounded" ? "rounded" : "circle";
/** Marker text: digits (1, 2, 3) or letters (A, B, C). */
export type NumberLabel = "digits" | "letters" | "roman";
export const normalizeNumberLabel = (value: unknown): NumberLabel =>
  value === "letters" || value === "roman" ? value : "digits";
/** Arrow tool options: single (tapered), double headed, or a dot at the start. */
export type ArrowStyle = "single" | "double" | "dot" | "poly";
export const normalizeArrowStyle = (value: unknown): ArrowStyle =>
  value === "double" || value === "dot" || value === "poly" ? value : "single";
/** Line tool options: a plain line or a measuring line (end ticks); solid or dashed. */
export type LineKind = "straight" | "measure";
export const normalizeLineKind = (value: unknown): LineKind => (value === "measure" ? "measure" : "straight");
export type LineDash = "solid" | "dashed";
export const normalizeLineDash = (value: unknown): LineDash => (value === "dashed" ? "dashed" : "solid");
/** Ruler units: millimetre, centimetre, metre, inch. */
export type RulerUnit = "mm" | "cm" | "in";
export const RULER_UNITS: RulerUnit[] = ["mm", "cm", "in"];
/** Background of the ruler and protractor: see-through, or opaque white. */
export type RulerBg = "transparent" | "opaque";
export const normalizeRulerBg = (value: unknown): RulerBg => (value === "transparent" ? "transparent" : "opaque");
export const normalizeRulerUnit = (value: unknown): RulerUnit =>
  RULER_UNITS.includes(value as RulerUnit) ? (value as RulerUnit) : "cm";
// Keep the persisted field and native command name compatible with older builds.
export type RadialStyle = DrawingThemeId;
export const normalizeRadialStyle = normalizeDrawingTheme;

export type ZoomShape = "full" | "circle" | "rounded";
const normalizeZoomShape = (value: unknown): ZoomShape => (value === "circle" || value === "rounded" ? value : "full");
export type ZoomPanMode = "edge" | "follow";
const normalizeZoomPanMode = (value: unknown): ZoomPanMode => (value === "follow" ? "follow" : "edge");

/** Size of the single-icon toolbar buttons: full, two thirds, or one half. */
export type ToolbarIconSize = "full" | "twoThirds" | "half";
export const TOOLBAR_ICON_SCALE: Record<ToolbarIconSize, number> = { full: 1, twoThirds: 2 / 3, half: 1 / 2 };
/** New installs (and a reset toolbar) start with 2/3-size single icons. */
export const DEFAULT_ICON_SIZE: ToolbarIconSize = "twoThirds";
export const normalizeIconSize = (value: unknown): ToolbarIconSize =>
  value === "full" || value === "half" ? value : DEFAULT_ICON_SIZE;

interface DrawingToolbarState {
  radialShortcut: string[];
  /** Folder for saved PNG / JSON files; empty means the Downloads folder. */
  saveDir: string;
  /** Show the "Saved successfully" dialog after saving the screen as PNG / JSON. */
  showSaveDialog: boolean;
  setShowSaveDialog: (show: boolean) => void;
  /** Ask on quit whether to clear the screenshot history (records and image files). */
  askClearOnExit: boolean;
  setAskClearOnExit: (ask: boolean) => void;
  /** What happens on quit when it is not asked: clear the screenshot history or keep it. */
  clearOnExit: boolean;
  setClearOnExit: (clear: boolean) => void;
  /** Number of past snip regions remembered for the R key. */
  snipHistory: number;
  setSnipHistory: (count: number) => void;
  radialRightClick: boolean;
  radialStyle: RadialStyle;
  radialColors: [string, string];
  /** Screen magnifier panning: glide near the edges, or follow the pointer. */
  zoomPanMode: ZoomPanMode;
  zoomShape: ZoomShape;
  /** Show a short how-to hint whenever a drawing tool is chosen. */
  toolHints: boolean;
  /** Size of the single-icon buttons (tools, group, clear); grouped small icons never shrink. */
  iconSize: ToolbarIconSize;
  /** The four color swatches on the drawing toolbar. */
  toolbarColors: [string, string, string, string];
  hoverEdit: Partial<Record<DrawingTool, boolean>>;
  items: DrawingToolbarItem[];
  side: DrawingToolbarSide;
  /** Screen edge the toolbar was last left on when horizontal (null: vertical); reopened the same way. */
  lastEdge: "top" | "bottom" | null;
  numberStyle: NumberStyle;
  numberLabel: NumberLabel;
  setNumberLabel: (label: NumberLabel) => void;
  arrowStyle: ArrowStyle;
  setArrowStyle: (style: ArrowStyle) => void;
  lineKind: LineKind;
  setLineKind: (kind: LineKind) => void;
  lineDash: LineDash;
  setLineDash: (dash: LineDash) => void;
  rulerUnit: RulerUnit;
  setRulerUnit: (unit: RulerUnit) => void;
  arrowDash: LineDash;
  setArrowDash: (dash: LineDash) => void;
  shapeDash: LineDash;
  setShapeDash: (dash: LineDash) => void;
  rulerBg: RulerBg;
  setRulerBg: (bg: RulerBg) => void;
  textOutline: TextOutline;
}

interface DrawingToolbarActions {
  setRadialShortcut: (shortcut: string[]) => void;
  setSaveDir: (dir: string) => void;
  setRadialRightClick: (enabled: boolean) => void;
  setRadialStyle: (style: RadialStyle) => void;
  setRadialColor: (index: 0 | 1, color: string) => void;
  setToolbarColor: (index: 0 | 1 | 2 | 3, color: string) => void;
  setZoomPanMode: (mode: ZoomPanMode) => void;
  setZoomShape: (shape: ZoomShape) => void;
  setToolHints: (enabled: boolean) => void;
  setIconSize: (size: ToolbarIconSize) => void;
  setHoverEdit: (id: DrawingTool, enabled: boolean) => void;
  setItems: (items: DrawingToolbarItem[]) => void;
  setToolVisible: (id: ToolbarItemId, visible: boolean) => void;
  setSide: (side: DrawingToolbarSide) => void;
  setLastEdge: (edge: "top" | "bottom" | null) => void;
  setNumberStyle: (style: NumberStyle) => void;
  setTextOutline: (outline: TextOutline) => void;
  resetToolbar: () => void;
}

export type DrawingToolbarStore = DrawingToolbarState & DrawingToolbarActions;

// Older settings without the magnifier get it appended (its original place, after the tools).
export const DEFAULT_DRAWING_TOOLBAR_ITEMS: DrawingToolbarItem[] = TOOLBAR_ITEM_IDS.map(
  (id) => ({ id, visible: true }),
);
export const DEFAULT_DRAWING_TOOLBAR_SIDE: DrawingToolbarSide = "right";

const validToolIds = new Set<ToolbarItemId>(TOOLBAR_ITEM_IDS);

export const normalizeDrawingToolbarItems = (
  items: DrawingToolbarItem[] | undefined,
): DrawingToolbarItem[] => {
  const normalized: DrawingToolbarItem[] = [];
  const seen = new Set<ToolbarItemId>();

  for (const item of items ?? []) {
    if (!validToolIds.has(item.id) || seen.has(item.id)) continue;
    normalized.push({
      id: item.id,
      visible: item.id === "pointer" ? true : item.visible !== false,
    });
    seen.add(item.id);
  }

  for (const item of DEFAULT_DRAWING_TOOLBAR_ITEMS) {
    if (!seen.has(item.id)) normalized.push({ ...item });
  }

  return normalized;
};

const normalizeDrawingToolbarSide = (side: unknown): DrawingToolbarSide =>
  side === "left" || side === "top" || side === "bottom" ? side : DEFAULT_DRAWING_TOOLBAR_SIDE;

// The Q circular-menu shortcut was removed; the field stays only for old settings files.
const normalizeRadialShortcut = (_value?: unknown): string[] => [];

export const DEFAULT_SNIP_HISTORY = 10;
export const MAX_SNIP_HISTORY = 50;
/** How many past snip regions the R key can step back through (1-50, default 10). */
export const normalizeSnipHistory = (value: unknown): number => {
  const n = typeof value === "number" ? value : Number(value);
  return Number.isFinite(n) ? Math.min(MAX_SNIP_HISTORY, Math.max(1, Math.round(n))) : DEFAULT_SNIP_HISTORY;
};
const normalizeSaveDir = (value: unknown): string =>
  typeof value === "string" ? value.trim() : "";

const createDrawingToolbarStore = createSyncedStore<DrawingToolbarStore>(
  DRAWING_TOOLBAR_STORE,
  (set) => ({
    radialShortcut: [],
    saveDir: "",
    showSaveDialog: true,
    setShowSaveDialog: (show) => set({ showSaveDialog: show !== false }),
    askClearOnExit: true,
    setAskClearOnExit: (ask) => set({ askClearOnExit: ask !== false }),
    clearOnExit: false,
    setClearOnExit: (clear) => set({ clearOnExit: clear === true }),
    snipHistory: DEFAULT_SNIP_HISTORY,
    setSnipHistory: (count) => set({ snipHistory: normalizeSnipHistory(count) }),
    radialRightClick: true,
    radialStyle: "pearl",
    radialColors: [...DEFAULT_RADIAL_COLORS],
    toolbarColors: [...DEFAULT_TOOLBAR_COLORS],
    zoomPanMode: "edge",
    zoomShape: "full",
    setZoomShape: (shape) => set({ zoomShape: normalizeZoomShape(shape) }),
    toolHints: true,
    setToolHints: (enabled) => set({ toolHints: enabled }),
    setZoomPanMode: (mode) => set({ zoomPanMode: normalizeZoomPanMode(mode) }),
    iconSize: DEFAULT_ICON_SIZE,
    setIconSize: (size) => set({ iconSize: normalizeIconSize(size) }),
    setToolbarColor: (index, color) => set((state) => {
      const colors = [...state.toolbarColors];
      colors[index] = color;
      return { toolbarColors: normalizeToolbarColors(colors) };
    }),
    setRadialColor: (index, color) => set((state) => {
      const colors = [...state.radialColors];
      colors[index] = color;
      return { radialColors: normalizeRadialColors(colors) };
    }),
    setRadialStyle: (style) => set({ radialStyle: normalizeRadialStyle(style) }),
    setRadialRightClick: (enabled) => set({ radialRightClick: enabled }),
    setRadialShortcut: (shortcut) => set({ radialShortcut: normalizeRadialShortcut(shortcut) }),
    setSaveDir: (dir) => set({ saveDir: normalizeSaveDir(dir) }),
    hoverEdit: {},
    setHoverEdit: (id, enabled) => set((state) => ({ hoverEdit: { ...state.hoverEdit, [id]: enabled } })),
    items: DEFAULT_DRAWING_TOOLBAR_ITEMS.map((item) => ({ ...item })),
    side: DEFAULT_DRAWING_TOOLBAR_SIDE,
    lastEdge: null,
    numberStyle: "circle",
    numberLabel: "digits",
    setNumberLabel: (label) => set({ numberLabel: normalizeNumberLabel(label) }),
    arrowStyle: "single",
    setArrowStyle: (style) => set({ arrowStyle: normalizeArrowStyle(style) }),
    lineKind: "straight",
    setLineKind: (kind) => set({ lineKind: normalizeLineKind(kind) }),
    lineDash: "solid",
    setLineDash: (dash) => set({ lineDash: normalizeLineDash(dash) }),
    rulerUnit: "cm",
    setRulerUnit: (unit) => set({ rulerUnit: normalizeRulerUnit(unit) }),
    arrowDash: "solid",
    setArrowDash: (dash) => set({ arrowDash: normalizeLineDash(dash) }),
    shapeDash: "solid",
    setShapeDash: (dash) => set({ shapeDash: normalizeLineDash(dash) }),
    rulerBg: "opaque",
    setRulerBg: (bg) => set({ rulerBg: normalizeRulerBg(bg) }),
    textOutline: { ...DEFAULT_TEXT_OUTLINE },
    setTextOutline: (outline) => set({ textOutline: normalizeTextOutline(outline) }),
    setNumberStyle: (style) => set({ numberStyle: normalizeNumberStyle(style) }),
    setItems: (items) => set({ items: normalizeDrawingToolbarItems(items) }),
    setToolVisible: (id, visible) =>
      set((state) => ({
        items: normalizeDrawingToolbarItems(
          state.items.map((item) =>
            item.id === id ? { ...item, visible: id === "pointer" ? true : visible } : item,
          ),
        ),
      })),
    setSide: (side) => set({ side: normalizeDrawingToolbarSide(side), lastEdge: null }),
    setLastEdge: (lastEdge) => set({ lastEdge }),
    resetToolbar: () =>
      set({
        radialShortcut: [],
        radialRightClick: true,
        radialStyle: "pearl",
        radialColors: [...DEFAULT_RADIAL_COLORS],
        toolbarColors: [...DEFAULT_TOOLBAR_COLORS],
        iconSize: DEFAULT_ICON_SIZE,
        hoverEdit: {},
        items: DEFAULT_DRAWING_TOOLBAR_ITEMS.map((item) => ({ ...item })),
        side: DEFAULT_DRAWING_TOOLBAR_SIDE,
        lastEdge: null,
      }),
  }),
  (config) =>
    persist(config, {
      name: DRAWING_TOOLBAR_STORE,
      storage: createJSONStorage(() => tauriStorage),
      version: 14,
      migrate: (persistedState, version) => {
        const state = persistedState as Partial<DrawingToolbarState>;
        return {
          radialShortcut: normalizeRadialShortcut(state.radialShortcut),
          saveDir: normalizeSaveDir(state.saveDir),
          snipHistory: normalizeSnipHistory(state.snipHistory),
          showSaveDialog: state.showSaveDialog !== false,
          askClearOnExit: state.askClearOnExit !== false,
          clearOnExit: state.clearOnExit === true,
          radialRightClick: normalizeRadialRightClick(state.radialRightClick),
          radialStyle: normalizeRadialStyle(state.radialStyle),
          radialColors: normalizeRadialColors(state.radialColors),
          toolbarColors: normalizeToolbarColors(state.toolbarColors),
          zoomPanMode: normalizeZoomPanMode(state.zoomPanMode),
          zoomShape: normalizeZoomShape(state.zoomShape),
          toolHints: state.toolHints !== false,
          iconSize: normalizeIconSize(state.iconSize),
          items: normalizeDrawingToolbarItems(state.items),
          side: normalizeDrawingToolbarSide(state.side),
          lastEdge: state.lastEdge === "top" || state.lastEdge === "bottom" ? state.lastEdge : null,
          numberStyle: normalizeNumberStyle(state.numberStyle),
          numberLabel: normalizeNumberLabel(state.numberLabel),
          arrowStyle: normalizeArrowStyle(state.arrowStyle),
          lineKind: normalizeLineKind(state.lineKind),
          lineDash: normalizeLineDash(state.lineDash),
          rulerUnit: normalizeRulerUnit(state.rulerUnit),
          arrowDash: normalizeLineDash(state.arrowDash),
          shapeDash: normalizeLineDash(state.shapeDash),
          rulerBg: normalizeRulerBg(state.rulerBg),
          // Before v14 the outline colour defaulted to white; the default is black now.
          textOutline: version < 14
            ? { ...normalizeTextOutline(state.textOutline), color: DEFAULT_TEXT_OUTLINE.color }
            : normalizeTextOutline(state.textOutline),
          hoverEdit: state.hoverEdit ?? {},
        };
      },
      merge: (persistedState, currentState) => {
        const state = persistedState as Partial<DrawingToolbarState>;
        return {
          ...currentState,
          radialShortcut: normalizeRadialShortcut(state.radialShortcut),
          saveDir: normalizeSaveDir(state.saveDir),
          snipHistory: normalizeSnipHistory(state.snipHistory),
          showSaveDialog: state.showSaveDialog !== false,
          askClearOnExit: state.askClearOnExit !== false,
          clearOnExit: state.clearOnExit === true,
          radialRightClick: normalizeRadialRightClick(state.radialRightClick),
          radialStyle: normalizeRadialStyle(state.radialStyle),
          radialColors: normalizeRadialColors(state.radialColors),
          toolbarColors: normalizeToolbarColors(state.toolbarColors),
          zoomPanMode: normalizeZoomPanMode(state.zoomPanMode),
          zoomShape: normalizeZoomShape(state.zoomShape),
          toolHints: state.toolHints !== false,
          iconSize: normalizeIconSize(state.iconSize),
          hoverEdit: state.hoverEdit ?? {},
          items: normalizeDrawingToolbarItems(state.items),
          side: normalizeDrawingToolbarSide(state.side),
          lastEdge: state.lastEdge === "top" || state.lastEdge === "bottom" ? state.lastEdge : null,
          numberStyle: normalizeNumberStyle(state.numberStyle),
          numberLabel: normalizeNumberLabel(state.numberLabel),
          arrowStyle: normalizeArrowStyle(state.arrowStyle),
          lineKind: normalizeLineKind(state.lineKind),
          lineDash: normalizeLineDash(state.lineDash),
          rulerUnit: normalizeRulerUnit(state.rulerUnit),
          arrowDash: normalizeLineDash(state.arrowDash),
          shapeDash: normalizeLineDash(state.shapeDash),
          rulerBg: normalizeRulerBg(state.rulerBg),
          textOutline: normalizeTextOutline(state.textOutline),
        };
      },
    }),
);

export const useDrawingToolbar = createDrawingToolbarStore(
  getCurrentWindow().label === "settings",
);
