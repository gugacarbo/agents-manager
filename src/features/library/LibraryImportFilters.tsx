import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import type {
	ImportAgentFilter,
	ImportCategoryFilter,
	ImportFilters,
	ImportSourceFilter,
} from "./library-import-utils";

interface LibraryImportFiltersProps {
	filters: ImportFilters;
	onChange: (next: ImportFilters) => void;
	visibleCount: number;
	selectedCount: number;
	loading: boolean;
	onSelectAllVisible: () => void;
	onClearSelection: () => void;
	onRefresh: () => void;
}

export function LibraryImportFilters({
	filters,
	onChange,
	visibleCount,
	selectedCount,
	loading,
	onSelectAllVisible,
	onClearSelection,
	onRefresh,
}: LibraryImportFiltersProps) {
	const { t } = useTranslation();
	const id = useId();
	return (
		<div className="space-y-3 rounded-lg border border-border bg-muted/30 p-3">
			<div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<div className="space-y-1">
					<Label htmlFor={`${id}-category`}>{t("library.category")}</Label>
					<Select
						value={filters.category}
						onValueChange={(category) =>
							onChange({
								...filters,
								category: category as ImportCategoryFilter,
							})
						}
					>
						<SelectTrigger id={`${id}-category`} size="sm" className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="all">{t("library.allcategories")}</SelectItem>
							<SelectItem value="mcps">{t("library.mcps")}</SelectItem>
							<SelectItem value="skills">{t("library.skills")}</SelectItem>
							<SelectItem value="rules">{t("library.rules")}</SelectItem>
							<SelectItem value="settings">{t("settings.title")}</SelectItem>
						</SelectContent>
					</Select>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-agent`}>{t("library.agent")}</Label>
					<Select
						value={filters.agent}
						onValueChange={(agent) =>
							onChange({
								...filters,
								agent: agent as ImportAgentFilter,
							})
						}
					>
						<SelectTrigger id={`${id}-agent`} size="sm" className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="all">{t("library.allagents")}</SelectItem>
							<SelectItem value="claude-code">
								{t("library.claudecode")}
							</SelectItem>
							<SelectItem value="codex">{t("accounts.codex.title")}</SelectItem>
							<SelectItem value="antigravity">
								{t("library.antigravity")}
							</SelectItem>
						</SelectContent>
					</Select>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-source`}>{t("library.source")}</Label>
					<Select
						value={filters.source}
						onValueChange={(source) =>
							onChange({
								...filters,
								source: source as ImportSourceFilter,
							})
						}
					>
						<SelectTrigger id={`${id}-source`} size="sm" className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="all">{t("library.allsources")}</SelectItem>
							<SelectItem value="global">{t("library.global")}</SelectItem>
							<SelectItem value="project">{t("library.project")}</SelectItem>
							<SelectItem value="ssh">{t("library.ssh")}</SelectItem>
						</SelectContent>
					</Select>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-search`}>{t("library.search")}</Label>
					<Input
						id={`${id}-search`}
						placeholder={t("library.filterbynameorsource")}
						value={filters.query}
						onChange={(e) =>
							onChange({
								...filters,
								query: e.target.value,
							})
						}
					/>
				</div>
			</div>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<ButtonGroup>
					<Button
						size="sm"
						variant="outline"
						disabled={visibleCount === 0}
						onClick={onSelectAllVisible}
					>
						{t("library.selectallvisible")}
					</Button>
					<Button
						size="sm"
						variant="outline"
						disabled={selectedCount === 0}
						onClick={onClearSelection}
					>
						{t("library.clearselection")}
					</Button>
				</ButtonGroup>
				<Button
					size="sm"
					variant="outline"
					disabled={loading}
					onClick={onRefresh}
				>
					{t("library.refreshscan")}
				</Button>
			</div>
		</div>
	);
}
