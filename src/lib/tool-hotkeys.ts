import type { DrawingTool, ToolbarItemId } from "@/lib/drawing-tools";

/** Keys 1 2 … 9 0 - = take the visible buttons in toolbar order (see `hotkeyItems`). */
export const TOOL_HOTKEY_LABELS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "="];
/** Text has a letter of its own so it never takes a number. */
export const TEXT_HOTKEY_LABEL = "T";

interface ToolbarItemLike {
  id: ToolbarItemId;
  visible: boolean;
}

/** What a tool hotkey can trigger: a drawing tool, or the screenshot-and-pin button. */
export type HotkeyItem = DrawingTool | "snip";

/** Buttons with a number key, in key order. The pointer, text (T) and the magnifier (own shortcut) are left out. */
export const hotkeyItems = (items: ToolbarItemLike[]): HotkeyItem[] =>
  items
    .filter((item) => item.visible && item.id !== "pointer" && item.id !== "text" && item.id !== "zoom")
    .map((item) => item.id as HotkeyItem)
    .slice(0, TOOL_HOTKEY_LABELS.length);

/** Key label (1…=, or T) shown for each button that has one. */
export const hotkeyLabels = (items: ToolbarItemLike[]): Partial<Record<ToolbarItemId, string>> => {
  const labels: Partial<Record<ToolbarItemId, string>> = {};
  hotkeyItems(items).forEach((id, index) => { labels[id] = TOOL_HOTKEY_LABELS[index]; });
  if (items.some((item) => item.id === "text" && item.visible)) labels.text = TEXT_HOTKEY_LABEL;
  return labels;
};

/** Slot of a physical key: its position in the 1…= row (main row or number pad), -1 for T, `null` for any other key.
 *  Keys are matched by position, so IMEs and layouts do not matter. */
export const hotkeySlotForCode = (code: string): number | null => {
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code);
  if (digit) return (Number(digit[1]) + 9) % 10;
  if (code === "Minus" || code === "NumpadSubtract") return 10;
  if (code === "Equal") return 11;
  return code === "KeyT" ? -1 : null;
};

/** What a slot triggers, if anything. */
export const hotkeyItemForSlot = (slot: number, items: ToolbarItemLike[]): HotkeyItem | null =>
  slot < 0
    ? (items.some((item) => item.id === "text" && item.visible) ? "text" : null)
    : hotkeyItems(items)[slot] ?? null;

/** What a key press triggers, if anything. */
export const hotkeyItemForCode = (code: string, items: ToolbarItemLike[]): HotkeyItem | null => {
  const slot = hotkeySlotForCode(code);
  return slot === null ? null : hotkeyItemForSlot(slot, items);
};
