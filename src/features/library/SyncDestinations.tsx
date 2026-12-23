import type { TFunction } from "i18next";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Label } from "@/components/ui/label";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type { AgentKind, Category, SyncSelection } from "@/lib/ipc/library";
import type { Project } from "@/lib/ipc/projects";

const agents = ["claude-code", "codex", "antigravity"] as const;

const agentLabelKeys: Record<
	(typeof agents)[number],
	"library.claudecode" | "library.codex" | "library.antigravity"
> = {
	"claude-code": "library.claudecode",
	codex: "library.codex",
	antigravity: "library.antigravity",
};

export function selectionKey(selection: SyncSelection) {
	return `${selection.agent}:${selection.scope}:${selection.projectId ?? ""}:${selection.sshEnvId ?? ""}`;
}

function destinationLabel(
	option: SyncSelection,
	projectList: Project[],
	sshEnvs: SshEnvironment[],
	t: TFunction,
) {
	const labelKey = agentLabelKeys[option.agent as (typeof agents)[number]];
	const agentName = labelKey ? t(labelKey) : option.agent;
	if (option.sshEnvId) {
		const envName =
			sshEnvs.find((env) => env.id === option.sshEnvId)?.name ??
			option.sshEnvId;
		return `${agentName} · ${t("library.sshdestination", { name: envName })}`;
	}
	const scopeName =
		option.scope === "global"
			? t("library.global")
			: (projectList.find((project) => project.id === option.projectId)?.name ??
				option.projectId ??
				t("library.project"));
	return `${agentName} · ${scopeName}`;
}

interface SyncDestinationsProps {
	category: Category;
	itemAgent?: AgentKind | null;
	sourceIsSsh?: boolean;
	busy: boolean;
	projectList: Project[];
	sshEnvs: SshEnvironment[];
	targets: SyncSelection[];
	onToggle: (option: SyncSelection) => void;
	onCopyChange: (option: SyncSelection, copy: boolean) => void;
}

export function SyncDestinations({
	category,
	itemAgent,
	sourceIsSsh = false,
	busy,
	projectList,
	sshEnvs,
	targets,
	onToggle,
	onCopyChange,
}: SyncDestinationsProps) {
	const { t } = useTranslation();
	const id = useId();
	const visibleAgents =
		category === "settings" && itemAgent
			? agents.filter((agent) => agent === itemAgent)
			: agents;

	const localGlobalOptions: SyncSelection[] = visibleAgents.map((agent) => ({
		agent,
		scope: "global" as const,
	}));
	const availableProjects = projectList.filter((project) => project.available);
	// Antigravity has no settings file per project.
	const projectAgents =
		category === "settings"
			? visibleAgents.filter((agent) => agent !== "antigravity")
			: visibleAgents;
	const localProjectOptions: SyncSelection[] = projectAgents.flatMap((agent) =>
		availableProjects.map((project) => ({
			agent,
			scope: "project" as const,
			projectId: project.id,
		})),
	);
	const sshOptions: SyncSelection[] = visibleAgents.flatMap((agent) =>
		sshEnvs.map((env) => ({
			agent,
			scope: "global" as const,
			sshEnvId: env.id,
		})),
	);

	function renderGroup(heading: string, options: SyncSelection[]) {
		if (options.length === 0) return null;
		return (
			<div className="space-y-1.5">
				<p className="text-xs font-medium text-muted-foreground">{heading}</p>
				<div className="space-y-1.5">
					{options.map((option) => {
						const key = selectionKey(option);
						const optId = `${id}-opt-${key}`;
						return (
							<div key={key} className="flex items-center gap-2">
								<Checkbox
									id={optId}
									checked={targets.some((value) => selectionKey(value) === key)}
									onCheckedChange={() => onToggle(option)}
								/>
								<Label htmlFor={optId} className="font-normal">
									{destinationLabel(option, projectList, sshEnvs, t)}
								</Label>
							</div>
						);
					})}
				</div>
			</div>
		);
	}

	const localSkillTargets =
		category === "skills" && !sourceIsSsh
			? targets.filter((option) => !option.sshEnvId)
			: [];

	return (
		<FieldSet disabled={busy} className="gap-3">
			<FieldLegend className="mb-0 text-base">
				{t("library.syncdestinations")}
			</FieldLegend>
			{renderGroup(t("library.localglobal"), localGlobalOptions)}
			{renderGroup(t("library.localprojects"), localProjectOptions)}
			{renderGroup(t("library.sshenvironments"), sshOptions)}
			{localSkillTargets.length > 0 ? (
				<div className="space-y-1.5 border-t border-border pt-2">
					{localSkillTargets.map((option) => {
						const key = selectionKey(option);
						const symlinkId = `${id}-symlink-${key}`;
						const label = t("library.usesymlinkfor", {
							destination: destinationLabel(option, projectList, sshEnvs, t),
						});
						return (
							<div key={`symlink:${key}`} className="flex items-center gap-2">
								<Checkbox
									id={symlinkId}
									checked={option.copy === false}
									onCheckedChange={(checked) =>
										onCopyChange(option, checked !== true)
									}
								/>
								<Label htmlFor={symlinkId} className="font-normal">
									{label}
								</Label>
							</div>
						);
					})}
				</div>
			) : null}
		</FieldSet>
	);
}
