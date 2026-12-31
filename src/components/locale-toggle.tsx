import { Button } from "@/components/ui/button";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { LOCALES, useLocale, useTranslation, type LocalePreference } from "@/lib/i18n";
import { invoke } from "@tauri-apps/api/core";
import { Check, Globe } from "lucide-react";

export function LocaleToggle() {
    const preference = useLocale((state) => state.preference);
    const setPreference = useLocale((state) => state.setPreference);
    const { locale, t } = useTranslation();
    const current = LOCALES.find((entry) => entry.value === locale);

    const select = (next: LocalePreference) => {
        setPreference(next);
        // The tray menu is built by the app itself: tell it the language now in use.
        invoke("set_tray_locale", { locale: useLocale.getState().locale }).catch((error) => {
            console.error("Failed to update tray locale:", error);
        });
    };
    const Row = ({ value, label }: { value: LocalePreference; label: string }) => (
        <DropdownMenuItem onClick={() => select(value)} className={preference === value ? "font-semibold" : ""}>
            <span className="flex-1">{label}</span>
            {preference === value && <Check className="size-4" />}
        </DropdownMenuItem>
    );

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="icon" title={`${t("Language")}: ${preference === "auto" ? t("Follow system") : current?.name}`}>
                    <Globe className="size-4" />
                    <span className="sr-only">{t("Language")}</span>
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" className="min-w-44">
                <Row value="auto" label={t("Follow system")} />
                <DropdownMenuSeparator />
                {LOCALES.map((entry) => <Row key={entry.value} value={entry.value} label={entry.name} />)}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
