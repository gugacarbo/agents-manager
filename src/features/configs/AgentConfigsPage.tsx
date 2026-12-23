import { Link } from "@tanstack/react-router";
import {
	ArrowUpRight,
	FileText,
	Plug,
	Puzzle,
	SlidersHorizontal,
} from "lucide-react";
import { useRef } from "react";
import { useTranslation } from "react-i18next";
import {
	ErrorState,
	LoadingState,
	PageShell,
	SplitWorkspace,
} from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ProjectAgentMcps } from "@/features/mcps";
import { useIsWideLayout } from "@/hooks/use-wide-layout";
import type { ConfigDocument, ConfigEntry } from "@/lib/ipc/configs";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { UnsavedGuard } from "@/lib/unsaved/UnsavedGuard";
import { useDirtyGuard, useGuardedLayout } from "@/lib/unsaved/use-dirty-guard";
import { ConfigEditor } from "./ConfigEditor";
import { PromoteButton } from "./PromoteButton";
import { useAgentConfigs } from "./use-agent-configs";

const names = {
	"claude-code": "Claude Code",
	codex: "Codex",
	antigravity: "Antigravity",
};
const categories = ["mcps", "skills", "rules", "settings"] as const;
const labels = {
	mcps: "MCPs",
	skills: "Skills",
	rules: "Rules",
	settings: "Settings",
};
const categoryIcons = {
	mcps: Plug,
	skills: Puzzle,
	rules: FileText,
	settings: SlidersHorizontal,
};

export function AgentConfigsPage({
	agentKind,
	projectId,
}: {
	agentKind: AgentSummary["kind"];
	projectId?: string;
}) {
	const { t } = useTranslation();
	const isWide = useIsWideLayout();
	const {
		project,
		entries,
		doc,
		error,
		loadFailed,
		projectMissing,
		retry,
		loading,
		open,
		removeProject,
		removingProject,
	} = useAgentConfigs(agentKind, projectId);
	const guard = useDirtyGuard();
	const splitLayout = useGuardedLayout(isWide, guard);
	// A remounted editor must start from what was last saved, not from the
	// document as it was first opened.
	const saved = useRef<{ opened: ConfigDocument; base: ConfigDocument }>(null);
	const renderListing = (layout: string) => (
		<div className={layout}>
			{categories.map((category) => {
				const Icon = categoryIcons[category];
				const files = entries.filter((entry) => entry.category === category);
				return (
					<section
						key={category}
						aria-label={labels[category]}
						className="min-w-0 rounded-xl border border-border bg-card"
					>
						<h2 className="flex items-center gap-2.5 border-b border-border px-4 py-3 text-sm font-semibold">
							<Icon
								className="size-4 text-muted-foreground"
								aria-hidden="true"
							/>
							{labels[category]}
						</h2>
						{files.length === 0 ? (
							<p className="px-4 py-5 text-sm text-muted-foreground">
								{t("configs.nofilesfound")}
							</p>
						) : (
							<ul className="divide-y divide-border">
								{files.map((entry) => (
									<ConfigFileRow
										key={entry.path}
										entry={entry}
										selected={entry.path === doc?.entry.path}
										onOpen={() => {
											const current = entry.path === doc?.entry.path;
											if (current && guard.isDirty()) return;
											guard.requestAction(() => open(entry));
										}}
									/>
								))}
							</ul>
						)}
					</section>
				);
			})}
		</div>
	);
	const editorPanel = doc ? (
		<div
			key={`${doc.entry.category}:${doc.entry.path}:${doc.sha256}`}
			className="space-y-3"
		>
			<ConfigEditor
				initial={saved.current?.opened === doc ? saved.current.base : doc}
				onDirtyChange={guard.setDirty}
				onBaseChange={(base) => {
					saved.current = { opened: doc, base };
				}}
			/>
			<PromoteButton document={doc} />
		</div>
	) : null;
	return (
		<PageShell
			title={t("configs.agenttitle", {
				agent: names[agentKind],
				scope: projectId
					? (project?.name ?? t("configs.project"))
					: t("configs.global"),
			})}
			description={t("configs.inspectnativeconfiguration")}
		>
			{project && (
				<p className="text-sm text-muted-foreground wrap-anywhere">
					{t("configs.projectconfiguration", { path: project.rootPath })}
				</p>
			)}
			{error && (
				<ErrorState
					title={t("configs.couldnotopenconfiguration")}
					message={error}
					action={
						projectMissing ? (
							<Button variant="outline" asChild>
								<Link to="/projects">{t("configs.backtoprojects")}</Link>
							</Button>
						) : loadFailed ? (
							<Button variant="outline" onClick={retry}>
								{t("configs.retry")}
							</Button>
						) : undefined
					}
				/>
			)}
			{projectId && project && !project.available && (
				<section
					aria-label={t("configs.projectunavailable")}
					className="space-y-3 rounded-xl border border-border bg-card p-4"
				>
					<p className="text-sm text-muted-foreground">
						{t("configs.projectunavailabledescription")}
					</p>
					<Button
						variant="outline"
						disabled={removingProject}
						onClick={() => removeProject(project.id)}
					>
						{t("projects.removefromlist")}
					</Button>
				</section>
			)}
			{projectId && project?.available && (
				<ProjectAgentMcps
					key={`${projectId}:${agentKind}`}
					projectId={projectId}
					agentKind={agentKind}
				/>
			)}
			{loading ? (
				<LoadingState message={t("configs.loadingconfigurationfiles")} />
			) : loadFailed ? null : splitLayout && doc ? (
				<SplitWorkspace
					defaultPrimarySize={40}
					primary={renderListing("grid gap-4 p-4")}
					secondary={<div className="p-4">{editorPanel}</div>}
				/>
			) : (
				<>
					{renderListing("grid gap-4 sm:grid-cols-2")}
					{editorPanel}
				</>
			)}
			<UnsavedGuard guard={guard} />
		</PageShell>
	);
}

function ConfigFileRow({
	entry,
	selected,
	onOpen,
}: {
	entry: ConfigEntry;
	selected: boolean;
	onOpen: () => void;
}) {
	const { t } = useTranslation();
	const file = (
		<span className="flex min-w-0 flex-col gap-0.5">
			<span className="font-medium wrap-anywhere">{entry.label}</span>
			<code className="text-xs leading-relaxed text-muted-foreground wrap-anywhere">
				{entry.path}
			</code>
		</span>
	);
	return (
		<li className="space-y-2 px-3 py-2.5">
			{/* Not-yet-existing entries open as an empty document (absence
			    hash) so the file can be created through the editor. */}
			<Button
				variant="ghost"
				aria-current={selected || undefined}
				className="h-auto w-full justify-between px-2 py-2 text-left whitespace-normal aria-current:bg-selection aria-current:text-selection-foreground"
				onClick={onOpen}
			>
				{file}
				<ArrowUpRight className="size-3.5 shrink-0" aria-hidden="true" />
			</Button>
			<div className="flex flex-wrap gap-2 px-2 pb-1">
				<Badge variant="muted" className="font-mono uppercase">
					{entry.format}
				</Badge>
				{!entry.exists && (
					<Badge variant="muted">{t("configs.notfound")}</Badge>
				)}
			</div>
		</li>
	);
}
