import { useEffect, useState } from "react";

import { AboutPage, AppearanceSettings, DrawingToolbarSettings, GeneralSettings, KeycapSettings, MacPermissionsPage, MouseSettings } from "@/components/settings";
import { useDrawingToolbar } from "@/stores/drawing_toolbar";
import { isDrawingToolItem } from "@/lib/drawing-tools";
import { useKeyEvent } from "@/stores/key_event";
import { useKeyStyle } from "@/stores/key_style";
import { ThemeModeToggle } from "@/components/theme-mode-toggle";
import { LocaleToggle } from "@/components/locale-toggle";
import { useAppVersion } from "@/lib/app-version";
import { useTranslation } from "@/lib/i18n";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Separator } from "@/components/ui/separator";
import { SidebarItem } from "@/components/ui/sidebar-item";
import { ComputerIcon, InformationSquareIcon, LockPasswordIcon, KeyboardIcon, Mouse09Icon, PaintBoardIcon, Settings03Icon } from "@hugeicons/core-free-icons";

const sideBar = [
    { id: "General", icon: Settings03Icon },
    { id: "Appearance", icon: ComputerIcon },
    { id: "Keycap", icon: KeyboardIcon },
    { id: "Drawing Toolbar", icon: PaintBoardIcon },
    { id: "Mouse", icon: Mouse09Icon },
]
const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);
const visibleSideBar = isMac ? [...sideBar, { id: "Mac Permissions", icon: LockPasswordIcon }] : sideBar;

// The Rust backend keeps its own copy of the shortcut / cursor / toolbar
// settings so the global input hook can act on them. It bootstraps by parsing
// the persisted frontend stores, but the frontend owns the format - so as soon
// as this (preloaded, hidden) settings window has rehydrated its stores, push
// the authoritative values to the backend once. Without this, a mismatch
// between the Rust parser and the store format silently reverts shortcuts to
// their defaults.
interface HydratableStore {
    persist?: {
        hasHydrated: () => boolean;
        onFinishHydration: (callback: () => void) => () => void;
    };
}

// createSyncedStore erases the persist middleware from the store's static
// type, so read the runtime persist API through a cast.
const waitForHydration = (store: unknown): Promise<void> => {
    const persistApi = (store as HydratableStore).persist;
    if (!persistApi || persistApi.hasHydrated()) {
        return Promise.resolve();
    }
    return new Promise((resolve) => {
        const unsubscribe = persistApi.onFinishHydration(() => {
            unsubscribe();
            resolve();
        });
    });
};

const pushSettingsToBackend = () => {
    const keyEvent = useKeyEvent.getState();
    invoke("set_toggle_shortcut", { shortcut: keyEvent.toggleShortcut }).catch(console.error);
    invoke("set_drawing_shortcuts", {
        toggleShortcut: keyEvent.drawingToggleShortcut,
        pointerShortcut: keyEvent.drawingPointerShortcut,
        clearShortcut: keyEvent.drawingClearShortcut,
        undoShortcut: keyEvent.drawingUndoShortcut,
        closeShortcut: keyEvent.drawingCloseShortcut,
        zoomShortcut: keyEvent.drawingZoomShortcut,
    }).catch(console.error);

    const toolbar = useDrawingToolbar.getState();
    invoke("set_drawing_toolbar_side", { side: toolbar.side }).catch(console.error);
    invoke("set_zoom_pan_mode", { edge: toolbar.zoomPanMode !== "follow" }).catch(console.error);
    invoke("set_zoom_lens_shape", { shape: toolbar.zoomShape === "circle" ? 1 : toolbar.zoomShape === "rounded" ? 2 : 0 }).catch(console.error);
    invoke("set_drawing_radial_menu", {
        shortcut: toolbar.radialShortcut,
        rightClick: toolbar.radialRightClick,
        style: toolbar.radialStyle,
        colors: toolbar.radialColors,
        tools: toolbar.items.filter((item) => item.visible && isDrawingToolItem(item.id)).map((item) => item.id),
    }).catch(console.error);

    const mouse = useKeyStyle.getState().mouse;
    invoke("set_cursor_settings", {
        keepHighlight: mouse.keepHighlight,
        size: mouse.size,
        color: mouse.color,
        opacity: mouse.opacity,
        thickness: mouse.thickness,
    }).catch(console.error);
};

const Settings = () => {
    const [activeTab, setActiveTab] = useState(sideBar[0].id);
    const { locale, t } = useTranslation();
    const version = useAppVersion();

    useEffect(() => {
        let cancelled = false;
        Promise.all([
            waitForHydration(useKeyEvent),
            waitForHydration(useDrawingToolbar),
            waitForHydration(useKeyStyle),
        ]).then(() => {
            if (!cancelled) pushSettingsToBackend();
        });
        return () => {
            cancelled = true;
        };
    }, []);

    // The tray menu can switch the cursor highlight; keep the stored setting (and its switch) in step.
    useEffect(() => {
        const unlisten = listen<boolean>("cursor-highlight-changed", (event) => {
            useKeyStyle.getState().setMouse({ keepHighlight: event.payload });
        });
        return () => {
            void unlisten.then((fn) => fn());
        };
    }, []);

    // Dialogs ask "don't show again" in other windows / the backend; keep the stored settings in step.
    useEffect(() => {
        const offSave = listen<boolean>("save-dialog-pref", (event) => {
            useDrawingToolbar.getState().setShowSaveDialog(event.payload);
        });
        const offExit = listen<{ ask: boolean; clear: boolean }>("exit-prefs", (event) => {
            useDrawingToolbar.getState().setAskClearOnExit(event.payload.ask);
            useDrawingToolbar.getState().setClearOnExit(event.payload.clear);
        });
        return () => {
            void offSave.then((fn) => fn());
            void offExit.then((fn) => fn());
        };
    }, []);

    // The backend runs the quit flow: tell it the settings and the (translated) dialog texts.
    const askClearOnExit = useDrawingToolbar((state) => state.askClearOnExit);
    const clearOnExit = useDrawingToolbar((state) => state.clearOnExit);
    const exitSaveDir = useDrawingToolbar((state) => state.saveDir);
    useEffect(() => {
        invoke("set_exit_prefs", {
            ask: askClearOnExit,
            clear: clearOnExit,
            dir: exitSaveDir || null,
            title: t("Quit Keyviz"),
            message: t("Clear the screenshot history records and image files?"),
            checkbox: t("Don't show this again"),
            clearLabel: t("Clear"),
            keepLabel: t("Keep"),
        }).catch(console.error);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [askClearOnExit, clearOnExit, exitSaveDir, locale]);

    useEffect(() => {
        document.documentElement.lang = locale;
        invoke("set_tray_locale", { locale }).catch((error) => {
            console.error("Failed to update tray locale:", error);
        });
    }, [locale]);

    return (
        <div className="flex w-screen h-screen overflow-hidden border-t bg-background">
            <div className="w-44 p-2 flex flex-col gap-y-1 rounded-xl">
                <div className="flex items-center m-2 mb-2 gap-x-2">
                    <img src="./logo.svg" alt="logo" className="w-8 h-8" />
                    <div className="flex flex-col gap-y-0.5">
                        <h1 className="text-sm font-semibold">Keyviz</h1>
                        <p className="text-xs text-gray-400">v{version}</p>
                    </div>
                </div>
                {
                    visibleSideBar.map((item) => (
                        <a key={item.id} onClick={() => setActiveTab(item.id)} className="cursor-pointer">
                            <SidebarItem item={{ title: t(item.id), icon: item.icon }} isActive={activeTab === item.id} />
                        </a>
                    ))
                }
                <div className="mt-auto flex gap-2 items-center">
                    <a key="about" onClick={() => setActiveTab("About")} className="flex-1 cursor-pointer">
                        <SidebarItem item={{ title: t("About"), icon: InformationSquareIcon }} isActive={activeTab === "About"} />
                    </a>
                    <LocaleToggle />
                    <ThemeModeToggle />
                </div>
            </div>
            <Separator orientation="vertical" />
            <ScrollArea className="flex-1 relative">
                {activeTab === "General" && <GeneralSettings />}
                {activeTab === "Appearance" && <AppearanceSettings />}
                {activeTab === "Keycap" && <KeycapSettings />}
                {activeTab === "Drawing Toolbar" && <DrawingToolbarSettings />}
                {activeTab === "Mouse" && <MouseSettings />}
                {activeTab === "Mac Permissions" && <MacPermissionsPage />}
                {activeTab === "About" && <AboutPage />}
            </ScrollArea>
        </div>
    );
}

export default Settings;
