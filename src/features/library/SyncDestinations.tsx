import { useId } from "react";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Label } from "@/components/ui/label";
import type { Category, SyncSelection } from "@/lib/library";
import type { Project } from "@/lib/projects";

const agents = [
	["claude-code", "Claude Code"],
	["codex", "Codex"],
	["antigravity", "Antigravity"],
] as const;

export function selectionKey(selection: SyncSelection) {
	return `${selection.agent}:${selection.scope}:${selection.projectId ?? ""}`;
}

function destinationLabel(option: SyncSelection, projectList: Project[]) {
	const agentName = agents.find(([agent]) => agent === option.agent)?.[1];
	const scopeName =
		option.scope === "global"
			? "Global"
			: projectList.find((project) => project.id === option.projectId)?.name;
	return `${agentName} · ${scopeName}`;
}

interface SyncDestinationsProps {
	category: Category;
	busy: boolean;
	projectList: Project[];
	targets: SyncSelection[];
	onToggle: (option: SyncSelection) => void;
	onCopyChange: (option: SyncSelection, copy: boolean) => void;
}

export function SyncDestinations({
	category,
	busy,
	projectList,
	targets,
	onToggle,
	onCopyChange,
}: SyncDestinationsProps) {
	const id = useId();
	const options: SyncSelection[] = agents.flatMap(([agent]) => [
		{ agent, scope: "global" as const },
		...projectList
			.filter((project) => project.available)
			.map((project) => ({
				agent,
				scope: "project" as const,
				projectId: project.id,
			})),
	]);

	return (
		<FieldSet disabled={busy} className="gap-2">
			<FieldLegend className="mb-0 text-base">Sync destinations</FieldLegend>
			{options.map((option) => {
				const optId = `${id}-opt-${selectionKey(option)}`;
				return (
					<div key={selectionKey(option)} className="flex items-center gap-2">
						<Checkbox
							id={optId}
							checked={targets.some(
								(value) => selectionKey(value) === selectionKey(option),
							)}
							onCheckedChange={() => onToggle(option)}
						/>
						<Label htmlFor={optId} className="font-normal">
							{destinationLabel(option, projectList)}
						</Label>
					</div>
				);
			})}
			{(category === "skills" || category === "rules") &&
				targets.map((option) => {
					const copyId = `${id}-copy-${selectionKey(option)}`;
					const copyLabel = `Use copy for ${destinationLabel(option, projectList)} (explicit fallback)`;
					return (
						<div
							key={`copy:${selectionKey(option)}`}
							className="flex items-center gap-2"
						>
							<Checkbox
								id={copyId}
								checked={option.copy ?? false}
								onCheckedChange={(checked) =>
									onCopyChange(option, checked === true)
								}
							/>
							<Label htmlFor={copyId} className="font-normal">
								{copyLabel}
							</Label>
						</div>
					);
				})}
		</FieldSet>
	);
}
