import { Moon, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";
export function AppearanceSetting({
	isDark,
	toggleTheme,
}: {
	isDark: boolean;
	toggleTheme: () => void;
}) {
	return (
		<section aria-labelledby="appearance-heading">
			<h2
				id="appearance-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				Appearance
			</h2>
			<div className="mt-3 flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
				<div className="flex items-start gap-3">
					<div className="rounded-md bg-muted p-2 text-muted-foreground">
						{isDark ? (
							<Moon className="size-4" aria-hidden="true" />
						) : (
							<Sun className="size-4" aria-hidden="true" />
						)}
					</div>
					<div>
						<p className="text-sm font-medium">Theme</p>
						<p className="mt-1 text-sm text-muted-foreground">
							Choose your preferred appearance.
						</p>
					</div>
				</div>
				<Button
					variant="outline"
					size="sm"
					onClick={toggleTheme}
					aria-label={`Theme: ${isDark ? "Dark" : "Light"}`}
				>
					{isDark ? "Dark" : "Light"}
				</Button>
			</div>
		</section>
	);
}
