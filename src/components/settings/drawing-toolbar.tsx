import {
  DRAWING_TOOL_BY_ID,
  type DrawingTool,
  type ToolbarItemId,
  TOOLBAR_ITEM_BY_ID,
} from "@/lib/drawing-tools";
import { useTranslation } from "@/lib/i18n";
import {
  type DrawingToolbarSide,
  type RadialStyle,
  MAX_SNIP_HISTORY,
  useDrawingToolbar,
} from "@/stores/drawing_toolbar";
import { DRAWING_THEMES, drawingThemeVariables } from "@/lib/drawing-themes";
import { Button } from "@/components/ui/button";
import { DrawingToolbarView } from "@/components/drawing-toolbar-view";
import { PresetColorPicker } from "@/components/settings/preset-color-picker";
import { Item, ItemActions, ItemContent, ItemDescription, ItemTitle } from "@/components/ui/item";
import { Switch } from "@/components/ui/switch";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { invoke } from "@tauri-apps/api/core";
import { open as openFolderDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  ChevronDown,
  ChevronUp,
  FolderOpen,
  GripVertical,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  RotateCcw,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

interface ToolbarDragSession {
  pointerId: number;
  sourceId: ToolbarItemId;
  targetId: ToolbarItemId;
}

export const DrawingToolbarSettings = () => {
  const { t } = useTranslation();
  const items = useDrawingToolbar((state) => state.items);
  const side = useDrawingToolbar((state) => state.side);
  const setItems = useDrawingToolbar((state) => state.setItems);
  const setToolVisible = useDrawingToolbar((state) => state.setToolVisible);
  const setSide = useDrawingToolbar((state) => state.setSide);
  const iconSize = useDrawingToolbar((state) => state.iconSize);
  const setIconSize = useDrawingToolbar((state) => state.setIconSize);
  const toolHints = useDrawingToolbar((state) => state.toolHints);
  const setToolHints = useDrawingToolbar((state) => state.setToolHints);
  const resetToolbar = useDrawingToolbar((state) => state.resetToolbar);
  const saveDir = useDrawingToolbar((state) => state.saveDir);
  const setSaveDir = useDrawingToolbar((state) => state.setSaveDir);
  const snipHistory = useDrawingToolbar((state) => state.snipHistory);
  const setSnipHistory = useDrawingToolbar((state) => state.setSnipHistory);
  const showSaveDialog = useDrawingToolbar((state) => state.showSaveDialog);
  const setShowSaveDialog = useDrawingToolbar((state) => state.setShowSaveDialog);
  const [effectiveSaveDir, setEffectiveSaveDir] = useState("");
  const radialRightClick = useDrawingToolbar((state) => state.radialRightClick);
  const setRadialRightClick = useDrawingToolbar((state) => state.setRadialRightClick);
  const radialStyle = useDrawingToolbar((state) => state.radialStyle);
  const setRadialStyle = useDrawingToolbar((state) => state.setRadialStyle);
  const radialColors = useDrawingToolbar((state) => state.radialColors);
  const toolbarColors = useDrawingToolbar((state) => state.toolbarColors);
  const setToolbarColor = useDrawingToolbar((state) => state.setToolbarColor);
  const setRadialColor = useDrawingToolbar((state) => state.setRadialColor);
  const [draggedTool, setDraggedTool] = useState<ToolbarItemId | null>(null);
  const [dropTarget, setDropTarget] = useState<ToolbarItemId | null>(null);
  const dragSession = useRef<ToolbarDragSession | null>(null);

  useEffect(() => {
    void invoke("set_drawing_toolbar_side", { side }).catch((error) => {
      console.error("Failed to update drawing toolbar side:", error);
    });
  }, [side]);

  useEffect(() => {
    void invoke<string>("drawing_export_dir", { dir: saveDir || null })
      .then(setEffectiveSaveDir)
      .catch(() => setEffectiveSaveDir(saveDir));
  }, [saveDir]);

  const chooseSaveDir = async () => {
    try {
      const selected = await openFolderDialog({
        directory: true,
        multiple: false,
        defaultPath: effectiveSaveDir || undefined,
      });
      if (typeof selected === "string") setSaveDir(selected);
    } catch (error) {
      console.error("Failed to choose save folder:", error);
    }
  };

  const reorder = (sourceId: ToolbarItemId, targetId: ToolbarItemId) => {
    if (sourceId === targetId) return;
    const next = items.map((item) => ({ ...item }));
    const sourceIndex = next.findIndex((item) => item.id === sourceId);
    const originalTargetIndex = next.findIndex((item) => item.id === targetId);
    if (sourceIndex < 0 || originalTargetIndex < 0) return;
    const [moved] = next.splice(sourceIndex, 1);
    let targetIndex = next.findIndex((item) => item.id === targetId);
    if (sourceIndex < originalTargetIndex) targetIndex += 1;
    next.splice(targetIndex, 0, moved);
    setItems(next);
  };

  const moveBy = (id: ToolbarItemId, offset: number) => {
    const index = items.findIndex((item) => item.id === id);
    const targetIndex = index + offset;
    if (index < 0 || targetIndex < 0 || targetIndex >= items.length) return;
    const next = items.map((item) => ({ ...item }));
    [next[index], next[targetIndex]] = [next[targetIndex], next[index]];
    setItems(next);
  };

  const finishDrag = () => {
    const session = dragSession.current;
    if (session) reorder(session.sourceId, session.targetId);
    dragSession.current = null;
    setDraggedTool(null);
    setDropTarget(null);
  };

  const cancelDrag = () => {
    dragSession.current = null;
    setDraggedTool(null);
    setDropTarget(null);
  };

  return (
    <div className="flex flex-col gap-y-4 p-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold">{t("Drawing Toolbar")}</h1>
          <p className="mt-1 text-sm text-muted-foreground">
            {t("Reorder drawing tools and choose which buttons appear in the toolbar.")}
          </p>
        </div>
        <Button variant="outline" size="sm" onClick={() => { resetToolbar(); }}>
          <RotateCcw className="mr-2 size-4" />
          {t("Restore Default Toolbar")}
        </Button>
      </div>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Toolbar Opening Side")}</ItemTitle>
          <ItemDescription>
            {t("Choose which side of the primary display the drawing toolbar opens on.")}
          </ItemDescription>
        </ItemContent>
        <ItemActions>
          <ToggleGroup
            type="single"
            variant="outline"
            size="sm"
            value={side}
            onValueChange={(value) => value && setSide(value as DrawingToolbarSide)}
          >
            <ToggleGroupItem value="left" aria-label={t("Left Side")} className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">
              <PanelLeft />
              {t("Left Side")}
            </ToggleGroupItem>
            <ToggleGroupItem value="right" aria-label={t("Right Side")} className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">
              <PanelRight />
              {t("Right Side")}
            </ToggleGroupItem>
            <ToggleGroupItem value="top" aria-label={t("Top Side")} className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">
              <PanelTop />
              {t("Top Side")}
            </ToggleGroupItem>
            <ToggleGroupItem value="bottom" aria-label={t("Bottom Side")} className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">
              <PanelBottom />
              {t("Bottom Side")}
            </ToggleGroupItem>
          </ToggleGroup>
        </ItemActions>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Toolbar Icon Size")}</ItemTitle>
          <ItemDescription>
            {t("Make the single-icon toolbar buttons smaller to fit small screens or large Windows text scaling. Small grouped icons keep their size. Drag the toolbar near the top or bottom edge of the screen to make it horizontal.")}
          </ItemDescription>
        </ItemContent>
        <ItemActions>
          <ToggleGroup
            type="single"
            variant="outline"
            size="sm"
            value={iconSize}
            onValueChange={(value) => value && setIconSize(value as "full" | "twoThirds" | "half")}
          >
            <ToggleGroupItem value="full" aria-label={t("Normal size")} className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">{t("Normal size")}</ToggleGroupItem>
            <ToggleGroupItem value="twoThirds" aria-label="2/3" className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">2/3</ToggleGroupItem>
            <ToggleGroupItem value="half" aria-label="1/2" className="data-[state=on]:bg-primary data-[state=on]:text-primary-foreground data-[state=on]:hover:bg-primary/90">1/2</ToggleGroupItem>
          </ToggleGroup>
        </ItemActions>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Tool usage hints")}</ItemTitle>
          <ItemDescription>{t("Show a short how-to hint at the toolbar each time a drawing tool is chosen.")}</ItemDescription>
        </ItemContent>
        <ItemActions>
          <Switch aria-label={t("Tool usage hints")} checked={toolHints} onCheckedChange={setToolHints} />
        </ItemActions>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Toolbar Colors")}</ItemTitle>
          <ItemDescription>{t("Choose the four colors shown on the drawing toolbar.")}</ItemDescription>
          <div className="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4">
            {([0, 1, 2, 3] as const).map((index) => (
              <div key={index} className="flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5">
                <span>{t("Color")} {index + 1}</span>
                <PresetColorPicker
                  value={toolbarColors[index]}
                  onChange={(color) => setToolbarColor(index, color)}
                  label={`${t("Toolbar Colors")} ${index + 1}`}
                />
              </div>
            ))}
          </div>
        </ItemContent>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Default Save Location")}</ItemTitle>
          <ItemDescription>{t("Folder for saved screen PNG files and JSON drawing projects. Files are named date-number, e.g. 20261112-01.png.")}</ItemDescription>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <code className="min-w-0 flex-1 truncate rounded-lg border bg-background px-3 py-1.5 text-sm" title={effectiveSaveDir}>
              {effectiveSaveDir || t("Downloads")}
            </code>
            <Button variant="outline" size="sm" onClick={() => void chooseSaveDir()}>
              <FolderOpen className="mr-2 size-4" />
              {t("Choose Folder")}
            </Button>
            <Button variant="outline" size="sm" disabled={!saveDir} onClick={() => setSaveDir("")}>
              <RotateCcw className="mr-2 size-4" />
              {t("Use Downloads")}
            </Button>
          </div>
        </ItemContent>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Screenshot Area History")}</ItemTitle>
          <ItemDescription>{t("How many past screenshot areas and captured images are remembered. Images are kept in the default save location as capture_history_01.webp, 02, 03... (01 is the newest). In the screenshot window, press R to reuse the last area (keep pressing for older ones); press , to show the previous captured image and . to show the next.")}</ItemDescription>
          <div className="mt-2 flex items-center gap-2">
            <input
              type="number"
              min={1}
              max={MAX_SNIP_HISTORY}
              value={snipHistory}
              aria-label={t("Screenshot Area History")}
              onChange={(event) => setSnipHistory(Number(event.target.value))}
              className="w-24 rounded-lg border bg-background px-3 py-1.5 text-sm"
            />
            <span className="text-sm text-muted-foreground">{t("times (1-50, default 10)")}</span>
          </div>
        </ItemContent>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <ItemTitle>{t("Show a reminder after saving the screen")}</ItemTitle>
          <ItemDescription>{t("Show the \"Saved successfully\" dialog after saving the current screen as PNG or JSON. When off, the file is saved automatically without any message.")}</ItemDescription>
        </ItemContent>
        <ItemActions>
          <Switch
            aria-label={t("Show a reminder after saving the screen")}
            checked={showSaveDialog}
            onCheckedChange={setShowSaveDialog}
          />
        </ItemActions>
      </Item>

      <h2 className="text-lg font-semibold">{t("Drawing Theme")}</h2>
      <Item variant="muted">
        <ItemContent>
          <ItemDescription>{t("Use one theme for the toolbar and circular menu. Default: 01 Pearl. Drawing colors are unchanged.")}</ItemDescription>
          <div className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-3" role="group" aria-label={t("Drawing Theme")}>
            {DRAWING_THEMES.map(({ id, label }) => (
              <button
                key={id}
                type="button"
                aria-pressed={radialStyle === id}
                onClick={() => setRadialStyle(id as RadialStyle)}
                className={`radial-style-card rounded-lg border p-3 text-sm transition-colors hover:border-primary focus-visible:outline-2 focus-visible:outline-primary ${radialStyle === id ? "border-primary bg-primary/5 ring-1 ring-primary" : "bg-background"}`}
              >
                <RadialStylePreview style={id as RadialStyle} />
                <span className="mt-2 flex items-center justify-center gap-1">
                  {t(label)}
                  {radialStyle === id && <Check className="size-3" aria-hidden="true" />}
                </span>
              </button>
            ))}
          </div>
        </ItemContent>
      </Item>

      <h2 className="text-lg font-semibold">{t("Circular Menu Settings")}</h2>
      <Item variant="muted">
        <ItemContent>
          <ItemDescription>{t("Choose the two quick colors shown in the circular menu. These colors do not change the toolbar palette.")}</ItemDescription>
          <div className="mt-2 grid gap-2 sm:grid-cols-2">
            {([0, 1] as const).map((index) => (
              <div key={index} className="flex items-center justify-between gap-3 rounded-lg border px-3 py-1.5">
                <span>{t(index === 0 ? "Quick Color 1" : "Quick Color 2")}</span>
                <PresetColorPicker
                  value={radialColors[index]}
                  onChange={(color) => setRadialColor(index, color)}
                  label={t(index === 0 ? "Quick Color 1" : "Quick Color 2")}
                />
              </div>
            ))}
          </div>
          <ItemDescription>{t("Click the blank center to dismiss the circular menu.")}</ItemDescription>
        </ItemContent>
      </Item>

      <Item variant="muted">
        <ItemContent>
          <label className="flex items-center justify-between gap-3 rounded-lg border p-3">
            <span>{t("Right-click to Open Circular Menu")}</span>
            <Switch checked={radialRightClick} onCheckedChange={setRadialRightClick} aria-label={t("Right-click to Open Circular Menu")} />
          </label>
          <ItemDescription>{t("While using a drawing tool, right-click the canvas to open the menu; right-click again to cancel. Pointer mode, text entry and toolbar context menus are unchanged.")}</ItemDescription>
          <ItemDescription>{t("In pointer mode, hold Left or Right Alt and click the right mouse button to open the circular menu. Press F7 (or your configured Return To Mouse Mode shortcut) to return to pointer mode, even when the toolbar is hidden.")}</ItemDescription>
        </ItemContent>
      </Item>

      <h2 className="text-lg font-semibold">{t("Customize Drawing Tools")}</h2>
      <Item variant="muted">
        <ItemContent>
          <ItemDescription>
            {t("Drag the rows or use the arrow buttons to change their order.")}
          </ItemDescription>
        </ItemContent>
      </Item>

      <div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_13rem]">
        <div className="flex flex-col gap-2">
          {items.map((item, index) => {
            const definition = TOOLBAR_ITEM_BY_ID[item.id];
            const Icon = definition.icon;
            return (
              <div
                key={item.id}
                data-toolbar-tool={item.id}
                className={`flex items-center gap-3 rounded-xl border bg-card p-3 transition ${
                  dropTarget === item.id ? "border-primary ring-2 ring-primary/20" : ""
                } ${item.visible ? "" : "opacity-55"} ${
                  draggedTool === item.id ? "scale-[0.99] opacity-70" : ""
                }`}
              >
                <button
                  type="button"
                  title={t("Drag to reorder")}
                  aria-label={`${t("Drag to reorder")}: ${t(definition.label)}`}
                  className="grid size-7 shrink-0 touch-none select-none place-items-center rounded-md text-muted-foreground hover:bg-muted active:cursor-grabbing"
                  style={{ cursor: draggedTool === item.id ? "grabbing" : "grab" }}
                  onPointerDown={(event) => {
                    if (event.button !== 0) return;
                    event.preventDefault();
                    event.currentTarget.setPointerCapture(event.pointerId);
                    dragSession.current = {
                      pointerId: event.pointerId,
                      sourceId: item.id,
                      targetId: item.id,
                    };
                    setDraggedTool(item.id);
                    setDropTarget(item.id);
                  }}
                  onPointerMove={(event) => {
                    const session = dragSession.current;
                    if (!session || session.pointerId !== event.pointerId) return;
                    const target = document
                      .elementFromPoint(event.clientX, event.clientY)
                      ?.closest<HTMLElement>("[data-toolbar-tool]");
                    const targetId = target?.dataset.toolbarTool as ToolbarItemId | undefined;
                    if (!targetId || !TOOLBAR_ITEM_BY_ID[targetId]) return;
                    session.targetId = targetId;
                    setDropTarget(targetId);
                  }}
                  onPointerUp={(event) => {
                    const session = dragSession.current;
                    if (!session || session.pointerId !== event.pointerId) return;
                    finishDrag();
                  }}
                  onPointerCancel={cancelDrag}
                >
                  <GripVertical className="size-5" />
                </button>
                <div className="grid size-10 shrink-0 place-items-center rounded-lg border bg-background">
                  <Icon />
                </div>
                <div className="min-w-0 flex-1">
                  <p className="font-medium">{t(definition.label)}</p>
                  {!definition.canHide && (
                    <p className="text-xs text-muted-foreground">
                      {t("Pointer is always available so drawing mode can be exited safely.")}
                    </p>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    disabled={index === 0}
                    title={t("Move Up")}
                    aria-label={t("Move Up")}
                    onClick={() => moveBy(item.id, -1)}
                  >
                    <ChevronUp />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    disabled={index === items.length - 1}
                    title={t("Move Down")}
                    aria-label={t("Move Down")}
                    onClick={() => moveBy(item.id, 1)}
                  >
                    <ChevronDown />
                  </Button>
                  <Switch
                    checked={item.visible}
                    disabled={!definition.canHide}
                    aria-label={`${t(definition.label)} ${t(item.visible ? "Shown" : "Hidden")}`}
                    onCheckedChange={(visible) => setToolVisible(item.id, visible)}
                  />
                </div>
              </div>
            );
          })}
        </div>

        <div className="sticky top-6 rounded-xl border bg-muted/40 p-4">
          <p className="mb-3 text-sm font-medium">{t("Toolbar Preview")}</p>
          <div className="mx-auto w-12">
            <DrawingToolbarView toolbarItems={items} radialStyle={radialStyle} colors={toolbarColors} color={toolbarColors[0]} preview />
          </div>
        </div>
      </div>
    </div>
  );
};

const PREVIEW_TOOLS: DrawingTool[] = ["pen", "arrow", "number", "eraser", "rectangle", "ellipse", "check-mark", "cross-mark", "text", "line", "select", "pointer"];

const RadialStylePreview = ({ style }: { style: RadialStyle }) => (
  <span className="drawing-theme-preview" style={drawingThemeVariables(style)} aria-hidden="true">
    <span className="theme-preview-toolbar">
      {["pointer", "pen", "arrow", "number", "rectangle"].map((id) => {
        const Icon = DRAWING_TOOL_BY_ID[id as DrawingTool].icon;
        return <span key={id} className={id === "pen" ? "active" : ""}><Icon /></span>;
      })}
    </span>
    <span className="radial-style-preview">
    <span className="radial-preview-ring radial-preview-outer" />
    <span className="radial-preview-ring radial-preview-inner" />
    {PREVIEW_TOOLS.map((id, index) => {
      const outer = index >= 6;
      const angle = (index % 6) * Math.PI / 3 - Math.PI / 2;
      const radius = outer ? 41 : 20;
      const Icon = DRAWING_TOOL_BY_ID[id].icon;
      return (
        <span key={id} className="radial-preview-icon" style={{ left: `${50 + Math.cos(angle) * radius}%`, top: `${50 + Math.sin(angle) * radius}%` }}>
          <Icon />
        </span>
      );
    })}
    <span className="radial-preview-center" />
    </span>
  </span>
);
