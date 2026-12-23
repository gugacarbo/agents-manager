import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { EmptyState, ListRow, SectionCard } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { getHomeDirectory } from "@/lib/ipc/home";
import type { LibraryItem } from "@/lib/ipc/library";
import { homeRelativePath } from "@/lib/utils/fish-path";
import { cn } from "@/lib/utils/utils";
import { formatAgentLabel, getCategoryLabelKey } from "./library-import-utils";
import { summarizeTargetDrift } from "./library-utils";

interface LibraryItemListProps {
	items: LibraryItem[];
	selectedId: string | null;
	hasFilters: boolean;
	embedded?: boolean;
	onSelect: (item: LibraryItem) => void;
	onClearFilters: () => void;
}

export function LibraryItemList({
	items,
	selectedId,
	hasFilters,
	embedded = false,
	onSelect,
	onClearFilters,
}: LibraryItemListProps) {
	const { t } = useTranslation();
	const home = useQuery({
		queryKey: ["home-directory"],
		queryFn: async () => (await getHomeDirectory()) ?? null,
		staleTime: Infinity,
	});
	return (
		<SectionCard
			title={t("library.libraryitems")}
			meta={t("library.itemcount", { count: items.length })}
			flush
			className={embedded ? "rounded-none border-0 shadow-none" : undefined}
		>
			{items.length === 0 ? (
				<EmptyState
					className="m-4 border-dashed bg-background"
					title={t("library.nomatchingitems")}
					description={t("library.nomatchingitemsdescription")}
					action={
						hasFilters ? (
							<Button variant="outline" size="sm" onClick={onClearFilters}>
								{t("library.clearfilters")}
							</Button>
						) : undefined
					}
				/>
			) : (
				<ul className="divide-y divide-border">
					{items.map((item) => {
						const drift = summarizeTargetDrift(item.targets);
						const isSelected = selectedId === item.id;
						return (
							<li key={item.id} className={cn(isSelected && "bg-muted/50")}>
								<ListRow
									title={
										<span className="flex flex-wrap items-center gap-2">
											<span
												className="line-clamp-2 min-w-0 wrap-break-word"
												title={item.name}
											>
												{item.name}
											</span>
											<Badge variant="muted">
												{t(getCategoryLabelKey(item.category))}
											</Badge>
											{item.agent ? (
												<Badge variant="default">
													{formatAgentLabel(item.agent)}
												</Badge>
											) : null}
											{item.sourceMissing ? (
												<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
													{t("library.missingsource")}
												</Badge>
											) : null}
										</span>
									}
									description={
										<span className="block truncate" title={item.sourcePath}>
											{homeRelativePath(
												item.sourcePath,
												home.data ?? undefined,
											)}
										</span>
									}
									meta={
										drift.tone === "destructive" ? (
											<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
												{t(drift.labelKey)}
											</Badge>
										) : (
											<Badge variant={drift.tone}>{t(drift.labelKey)}</Badge>
										)
									}
									actions={
										<Button
											variant={isSelected ? "secondary" : "ghost"}
											size="sm"
											aria-label={t("library.openitem", { name: item.name })}
											onClick={() => onSelect(item)}
										>
											{t("library.open")}
										</Button>
									}
								/>
							</li>
						);
					})}
				</ul>
			)}
		</SectionCard>
	);
}
