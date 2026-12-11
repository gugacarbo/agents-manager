import { useTranslation } from "react-i18next";
import { ActionToolbar } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import { Input } from "@/components/ui/input";
import { CATEGORY_OPTIONS, type CategoryFilter } from "./library-utils";

interface LibraryToolbarProps {
	searchQuery: string;
	categoryFilter: CategoryFilter;
	sourceBadge: string | null;
	filteredCount: number;
	totalCount: number;
	hasFilters: boolean;
	onSearchChange: (value: string) => void;
	onCategoryChange: (value: CategoryFilter) => void;
}

export function LibraryToolbar({
	searchQuery,
	categoryFilter,
	sourceBadge,
	filteredCount,
	totalCount,
	hasFilters,
	onSearchChange,
	onCategoryChange,
}: LibraryToolbarProps) {
	const { t } = useTranslation();
	return (
		<ActionToolbar
			surface="card"
			ariaLabel="Library filters"
			start={
				<>
					<Input
						aria-label={t("library.searchlibrary")}
						placeholder={t("library.searchitems")}
						value={searchQuery}
						onChange={(e) => onSearchChange(e.target.value)}
						className="w-full sm:w-56"
					/>
					<ButtonGroup
						className="flex-wrap"
						aria-label={t("library.categoryfilter")}
					>
						{CATEGORY_OPTIONS.map((option) => {
							const active = categoryFilter === option.value;
							return (
								<Button
									key={option.value}
									size="sm"
									variant={active ? "secondary" : "outline"}
									aria-pressed={active}
									onClick={() => onCategoryChange(option.value)}
								>
									{option.label}
								</Button>
							);
						})}
					</ButtonGroup>
				</>
			}
			end={
				<>
					{sourceBadge ? <Badge variant="muted">{sourceBadge}</Badge> : null}
					<span className="text-xs text-muted-foreground">
						{hasFilters
							? `${filteredCount} of ${totalCount} items`
							: `${totalCount} ${totalCount === 1 ? "item" : "items"}`}
					</span>
				</>
			}
		/>
	);
}
