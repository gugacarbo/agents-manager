import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import type { McpCatalogEntry } from "./mcp-data";
import { scopedDestinationLabel } from "./mcp-validation";

interface McpCatalogProps {
	scope: "global" | "agent";
	entries: McpCatalogEntry[];
	selectedName: string | null;
	hasSearch: boolean;
	onSelect: (name: string) => void;
	onClearSearch: () => void;
}

export function McpCatalog({
	scope,
	entries,
	selectedName,
	hasSearch,
	onSelect,
	onClearSearch,
}: McpCatalogProps) {
	const { t } = useTranslation();
	if (entries.length === 0) {
		return (
			<div className="space-y-3 p-4 text-sm text-muted-foreground">
				<p>{hasSearch ? t("mcps.nomatch") : t("mcps.empty")}</p>
				{hasSearch ? (
					<Button variant="outline" size="sm" onClick={onClearSearch}>
						{t("mcps.clearfilters")}
					</Button>
				) : null}
			</div>
		);
	}
	return (
		<ul
			aria-label={t("mcps.catalogtitle")}
			className="divide-y divide-border border-b border-border"
		>
			{entries.map((entry) => {
				const places = entry.locations
					.map(({ destination }) =>
						scopedDestinationLabel(destination, scope, t),
					)
					.join(", ");
				return (
					<li key={entry.name}>
						<Button
							variant="ghost"
							aria-current={entry.name === selectedName ? "true" : undefined}
							className="h-auto w-full flex-col items-start gap-0.5 rounded-none px-4 py-2.5 text-left whitespace-normal focus-visible:ring-inset aria-current:bg-selection aria-current:text-selection-foreground"
							onClick={() => onSelect(entry.name)}
						>
							<span className="wrap-anywhere">{entry.name}</span>
							<span className="text-xs font-normal text-muted-foreground wrap-anywhere">
								{places || t("mcps.off")}
							</span>
						</Button>
					</li>
				);
			})}
		</ul>
	);
}
