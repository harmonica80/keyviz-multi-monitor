import { Button } from "@/components/ui/button";
import { Item, ItemActions, ItemContent, ItemDescription, ItemTitle } from "@/components/ui/item";
import { useTranslation } from "@/lib/i18n";
import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";

const PANES = [
    {
        pane: "ScreenCapture",
        title: "Screen Recording",
        description: "Needed for: screen snip, pin note, mosaic, magnifier, saving a screenshot as PNG / JSON and the drawing background.",
    },
    {
        pane: "ListenEvent",
        title: "Input Monitoring",
        description: "Needed for: key display, mouse cursor highlight, global shortcuts (Ctrl+Z, Delete, Esc, shortcuts for tools) and Option + click to open the circular menu.",
    },
    {
        pane: "Accessibility",
        title: "Accessibility",
        description: "Needed for: keyboard and mouse detection while another app is in front, and (planned) operating the computer while zoomed in.",
    },
    {
        pane: "General",
        title: "Privacy & Security",
        description: "If macOS says Keyviz cannot be opened, open this pane and choose \"Open Anyway\" (or right-click the app in Applications and choose Open).",
    },
];

/** Only shown on macOS: which permission each feature needs, with a link to the matching pane. */
export const MacPermissionsPage = () => {
    const { t } = useTranslation();
    const [failed, setFailed] = useState(false);

    const open = (pane: string) => {
        setFailed(false);
        invoke("open_mac_privacy", { pane }).catch((error) => {
            console.error(error);
            setFailed(true);
        });
    };

    return (
        <div className="flex flex-col gap-y-3 p-4">
            <p className="text-sm text-muted-foreground">
                {t("macOS needs a few permissions before some Keyviz features work. Click a button to open the matching System Settings pane, switch Keyviz on, then quit and reopen Keyviz.")}
            </p>
            {PANES.map((item) => (
                <Item key={item.pane} variant="outline">
                    <ItemContent>
                        <ItemTitle>{t(item.title)}</ItemTitle>
                        <ItemDescription>{t(item.description)}</ItemDescription>
                    </ItemContent>
                    <ItemActions>
                        <Button variant="outline" size="sm" onClick={() => open(item.pane)}>
                            {t("Open settings")}
                        </Button>
                    </ItemActions>
                </Item>
            ))}
            <p className="text-xs text-muted-foreground">{t("Drawing tools, the toolbar, the circular menu and the select tool need no permission.")}</p>
            {failed && <p className="text-xs text-red-500">{t("Could not open System Settings")}</p>}
        </div>
    );
};
