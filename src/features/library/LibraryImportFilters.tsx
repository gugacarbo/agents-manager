import { useId } from "react";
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
	const id = useId();
	return (
		<div className="space-y-3 rounded-lg border border-border bg-muted/30 p-3">
			<div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<div className="space-y-1">
					<Label htmlFor={`${id}-category`}>Category</Label>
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
							<SelectItem value="all">All categories</SelectItem>
							<SelectItem value="mcps">MCPs</SelectItem>
							<SelectItem value="skills">Skills</SelectItem>
							<SelectItem value="rules">Rules</SelectItem>
							<SelectItem value="settings">Settings</SelectItem>
						</SelectContent>
					</Select>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-agent`}>Agent</Label>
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
							<SelectItem value="all">All agents</SelectItem>
							<SelectItem value="claude-code">Claude Code</SelectItem>
							<SelectItem value="codex">Codex</SelectItem>
							<SelectItem value="antigravity">Antigravity</SelectItem>
						</SelectContent>
					</Select>
				</div>
				<div className="space-y-1">
					<Label htmlFor={`${id}-source`}>Source</Label>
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
							<SelectItem value="all">All sources</SelectItem>
							<SelectItem value="global">Global</SelectItem>
							<SelectItem value="project">Project</SelectItem>
							<SelectItem value="ssh">SSH</SelectItem>
						</SelectContent>
					</Select>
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
				<ButtonGroup>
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
				</ButtonGroup>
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
