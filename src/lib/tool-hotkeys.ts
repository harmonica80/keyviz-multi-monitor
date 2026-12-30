import { isDrawingToolItem, type DrawingTool, type ToolbarItemId } from "@/lib/drawing-tools";

/** Keys 1 2 … 9 0 - = take the visible drawing tools in toolbar order (pointer and text are left out). */
export const TOOL_HOTKEY_LABELS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "="];
/** Text has a letter of its own so it never takes a number. */
export const TEXT_HOTKEY_LABEL = "T";

interface ToolbarItemLike {
  id: ToolbarItemId;
  visible: boolean;
}

/** Tools that have a number key, in the order of their keys. */
export const hotkeyTools = (items: ToolbarItemLike[]): DrawingTool[] =>
  items
    .filter((item) => item.visible && isDrawingToolItem(item.id) && item.id !== "pointer" && item.id !== "text")
    .map((item) => item.id as DrawingTool)
    .slice(0, TOOL_HOTKEY_LABELS.length);

/** Key label (1…=, or T) shown for each tool that has one. */
export const hotkeyLabels = (items: ToolbarItemLike[]): Partial<Record<DrawingTool, string>> => {
  const labels: Partial<Record<DrawingTool, string>> = {};
  hotkeyTools(items).forEach((id, index) => { labels[id] = TOOL_HOTKEY_LABELS[index]; });
  if (items.some((item) => item.id === "text" && item.visible)) labels.text = TEXT_HOTKEY_LABEL;
  return labels;
};

/** Position of a physical key in the 1…= row (main row or number pad); `null` for any other key. */
export const hotkeySlotForCode = (code: string): number | null => {
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit) return (Number(digit[1]) + 9) % 10;
  if (code === "Minus" || code === "NumpadSubtract") return 10;
  if (code === "Equal") return 11;
  return null;
};

/** The tool a key press selects, if any. Keys are matched by position, so IMEs and layouts do not matter. */
export const hotkeyToolForCode = (code: string, items: ToolbarItemLike[]): DrawingTool | null => {
  if (code === "KeyT") return items.some((item) => item.id === "text" && item.visible) ? "text" : null;
  const slot = hotkeySlotForCode(code);
  return slot === null ? null : hotkeyTools(items)[slot] ?? null;
};

/** Tool for a slot number sent by the Windows overlay (-1 means the T key). */
export const hotkeyToolForSlot = (slot: number, items: ToolbarItemLike[]): DrawingTool | null =>
  slot < 0 ? hotkeyToolForCode("KeyT", items) : hotkeyTools(items)[slot] ?? null;
