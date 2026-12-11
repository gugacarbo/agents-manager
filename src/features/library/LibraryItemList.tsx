import { useTranslation } from "react-i18next";
import { EmptyState, ListRow, SectionCard } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { LibraryItem } from "@/lib/ipc/library";
import { cn } from "@/lib/utils/utils";
import { formatAgentLabel, formatCategoryLabel } from "./library-import-utils";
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
	return (
		<SectionCard
			title={t("library.libraryitems")}
			meta={`${items.length} ${items.length === 1 ? "item" : "items"}`}
			flush
			className={embedded ? "rounded-none border-0 shadow-none" : undefined}
		>
			{items.length === 0 ? (
				<EmptyState
					className="m-4 border-dashed bg-background"
					title={t("library.nomatchingitems")}
					description="Adjust your search or category filter to see library items."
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
											<span>{item.name}</span>
											<Badge variant="muted">
												{formatCategoryLabel(item.category)}
											</Badge>
											{item.agent ? (
												<Badge variant="default">
													{formatAgentLabel(item.agent)}
												</Badge>
											) : null}
										</span>
									}
									description={
										<span className="break-all">{item.sourcePath}</span>
									}
									meta={
										drift.tone === "destructive" ? (
											<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
												{drift.label}
											</Badge>
										) : (
											<Badge variant={drift.tone}>{drift.label}</Badge>
										)
									}
									actions={
										<Button
											variant={isSelected ? "secondary" : "ghost"}
											size="sm"
											onClick={() => onSelect(item)}
										>
											Open {item.name}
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
