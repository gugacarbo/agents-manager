import {
	ArrowUpRight,
	FileText,
	Plug,
	Puzzle,
	SlidersHorizontal,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ErrorState, LoadingState, PageShell } from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	type ConfigDocument,
	type ConfigEntry,
	configs,
} from "@/lib/ipc/configs";
import { type Project, projects } from "@/lib/ipc/projects";
import type { AgentSummary } from "@/lib/ipc/schemas";
import { ConfigEditor } from "./ConfigEditor";
import { PromoteButton } from "./PromoteButton";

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
	const [project, setProject] = useState<Project | null>(null);
	const [entries, setEntries] = useState<ConfigEntry[]>([]);
	const [doc, setDoc] = useState<ConfigDocument | null>(null);
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(true);
	useEffect(() => {
		let active = true;
		setLoading(true);
		setDoc(null);
		setProject(null);
		if (projectId)
			projects
				.list()
				.then((items) => {
					if (active)
						setProject(items.find((item) => item.id === projectId) ?? null);
				})
				.catch((err) => {
					if (active) setError(projects.message(err));
				});
		configs
			.listForScope(projectId, agentKind)
			.then((result) => {
				if (active) setEntries(result);
			})
			.catch((err) => {
				if (active) setError(configs.message(err));
			})
			.finally(() => {
				if (active) setLoading(false);
			});
		return () => {
			active = false;
		};
	}, [agentKind, projectId]);
	async function open(entry: ConfigEntry) {
		try {
			setError("");
			const document = await configs.read(entry.path);
			setDoc({ ...document, entry });
		} catch (err) {
			setError(configs.message(err));
		}
	}
	return (
		<PageShell
			title={t("configs.agenttitle", {
				agent: names[agentKind],
				scope: projectId
					? (project?.name ?? t("configs.project"))
					: t("configs.global"),
			})}
			description={
				project
					? t("configs.projectconfiguration", { path: project.rootPath })
					: t("configs.inspectnativeconfiguration")
			}
		>
			{error && (
				<ErrorState
					title={t("configs.couldnotopenconfiguration")}
					message={error}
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
						onClick={() => {
							void projects
								.remove(project.id)
								.then(() => {
									setProject(null);
									setEntries([]);
								})
								.catch((err) => setError(projects.message(err)));
						}}
					>
						{t("projects.removefromlist")}
					</Button>
				</section>
			)}
			{loading ? (
				<LoadingState message={t("configs.loadingconfigurationfiles")} />
			) : (
				<div className="grid gap-4 sm:grid-cols-2">
					{categories.map((category) => {
						const Icon = categoryIcons[category];
						const files = entries.filter(
							(entry) => entry.category === category,
						);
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
												onOpen={() => void open(entry)}
											/>
										))}
									</ul>
								)}
							</section>
						);
					})}
				</div>
			)}
			{doc && (
				<div
					key={`${doc.entry.category}:${doc.entry.path}:${doc.sha256}`}
					className="space-y-3"
				>
					<ConfigEditor initial={doc} />
					<PromoteButton document={doc} />
				</div>
			)}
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
