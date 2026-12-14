import { Moon, Sun } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useTheme } from "@/components/shell/ThemeProvider";
import { Button } from "@/components/ui/button";

export function ThemeToggle() {
	const { t } = useTranslation();
	const { theme, toggleTheme } = useTheme();
	const isDark = theme === "dark";
	const label = isDark
		? t("shell.switchtolightmode")
		: t("shell.switchtodarkmode");

	return (
		<Button
			variant="outline"
			size="icon-sm"
			onClick={toggleTheme}
			aria-label={label}
			title={label}
		>
			{isDark ? (
				<Sun className="size-4" aria-hidden="true" />
			) : (
				<Moon className="size-4" aria-hidden="true" />
			)}
		</Button>
	);
}
