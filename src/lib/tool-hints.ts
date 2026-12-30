import type { DrawingTool } from "@/lib/drawing-tools";

/** One-line how-to for each tool (English keys; translated by `t`). */
export const TOOL_HINTS: Record<DrawingTool, string> = {
  pointer: "Pointer mode: the mouse works normally in other apps",
  select: "Select mode: drag to box-select objects, drag a selected object to move it, Delete removes the selection",
  pen: "Pen: hold the left button and drag to draw, wheel changes the thickness",
  eraser: "Eraser: drag over the objects you want to erase",
  line: "Line: drag to draw a straight line, wheel changes the thickness",
  arrow: "Arrow: drag to draw an arrow, wheel changes the thickness",
  rectangle: "Rectangle: drag to draw a rectangle, wheel changes the thickness",
  ellipse: "Ellipse: drag to draw an ellipse, wheel changes the thickness",
  text: "Text: click to type, Enter to finish, Esc to cancel",
  number: "Number: click to place the next number",
  "check-mark": "Check mark: click to place a check mark",
  "cross-mark": "Cross mark: click to place a cross mark",
  mosaic: "Mosaic: drag over the area you want to hide",
  ruler: "Ruler: click twice to set the start and end points",
  protractor: "Protractor: drag to place a protractor",
};
