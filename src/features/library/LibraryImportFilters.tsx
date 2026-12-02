import { useId } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	NativeSelect,
	NativeSelectOption,
} from "@/components/ui/native-select";
import type {
	ImportAgentFilter,
	ImportCategoryFilter,
	ImportFilters,
	ImportSourceFilter,
} from "./libraryImportUtils";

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
	const id = useId();
	return (
		<div className="space-y-3 rounded-lg border border-border bg-muted/30 p-3">
			<div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<div className="space-y-1">
					<Label htmlFor={`${id}-category`}>Category</Label>
					<NativeSelect
						id={`${id}-category`}
						size="sm"
						wrapperClassName="w-full"
						value={filters.category}
						onChange={(e) =>
							onChange({
								...filters,
								category: e.target.value as ImportCategoryFilter,
							})
						}
					>
						<NativeSelectOption value="all">All categories</NativeSelectOption>
						<NativeSelectOption value="mcps">MCPs</NativeSelectOption>
						<NativeSelectOption value="skills">Skills</NativeSelectOption>
						<NativeSelectOption value="rules">Rules</NativeSelectOption>
						<NativeSelectOption value="settings">Settings</NativeSelectOption>
					</NativeSelect>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-agent`}>Agent</Label>
					<NativeSelect
						id={`${id}-agent`}
						size="sm"
						wrapperClassName="w-full"
						value={filters.agent}
						onChange={(e) =>
							onChange({
								...filters,
								agent: e.target.value as ImportAgentFilter,
							})
						}
					>
						<NativeSelectOption value="all">All agents</NativeSelectOption>
						<NativeSelectOption value="claude-code">
							Claude Code
						</NativeSelectOption>
						<NativeSelectOption value="codex">Codex</NativeSelectOption>
						<NativeSelectOption value="antigravity">
							Antigravity
						</NativeSelectOption>
					</NativeSelect>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-source`}>Source</Label>
					<NativeSelect
						id={`${id}-source`}
						size="sm"
						wrapperClassName="w-full"
						value={filters.source}
						onChange={(e) =>
							onChange({
								...filters,
								source: e.target.value as ImportSourceFilter,
							})
						}
					>
						<NativeSelectOption value="all">All sources</NativeSelectOption>
						<NativeSelectOption value="global">Global</NativeSelectOption>
						<NativeSelectOption value="project">Project</NativeSelectOption>
						<NativeSelectOption value="ssh">SSH</NativeSelectOption>
					</NativeSelect>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-search`}>Search</Label>
					<Input
						id={`${id}-search`}
						placeholder="Filter by name or source…"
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
				<div className="flex flex-wrap gap-2">
					<Button
						size="sm"
						variant="outline"
						disabled={visibleCount === 0}
						onClick={onSelectAllVisible}
					>
						Select all visible
					</Button>
					<Button
						size="sm"
						variant="outline"
						disabled={selectedCount === 0}
						onClick={onClearSelection}
					>
						Clear selection
					</Button>
				</div>
				<Button
					size="sm"
					variant="outline"
					disabled={loading}
					onClick={onRefresh}
				>
					Refresh scan
				</Button>
			</div>
		</div>
	);
}
