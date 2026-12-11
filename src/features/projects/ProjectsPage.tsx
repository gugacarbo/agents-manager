import { Link } from "@tanstack/react-router";
import { ArrowUpRight, FolderOpen, FolderPlus } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	EmptyState,
	ErrorState,
	ListRow,
	LoadingState,
	PageShell,
	SectionCard,
} from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { i18n } from "@/lib/i18n";
import { type Project, projects } from "@/lib/ipc/projects";

export function ProjectsPage({ preview = false }: { preview?: boolean }) {
	const { t } = useTranslation();
	const pathInputId = useId();
	const [items, setItems] = useState<Project[]>([]);
	const [path, setPath] = useState("");
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(true);
	useEffect(() => {
		if (preview) return;
		let active = true;
		projects
			.list()
			.then((data) => {
				if (active) setItems(data);
			})
			.catch((err) => {
				if (active) setError(projects.message(err));
			})
			.finally(() => {
				if (active) setLoading(false);
			});
		return () => {
			active = false;
		};
	}, [preview]);
	async function add(event: React.FormEvent) {
		event.preventDefault();
		try {
			const item = await projects.register(path);
			setItems((old) => [
				...old.filter((project) => project.id !== item.id),
				item,
			]);
			setPath("");
			setError("");
			toast.success(i18n.t("projects.projectadded"));
		} catch (err) {
			setError(projects.message(err));
		}
	}
	async function remove(id: string) {
		try {
			await projects.remove(id);
			setItems((old) => old.filter((project) => project.id !== id));
			setError("");
			toast.success(i18n.t("projects.projectremoved"));
		} catch (err) {
			setError(projects.message(err));
		}
	}
	return (
		<PageShell
			title={t("projects.projects")}
			description="Register folders to inspect agent configuration within each project."
		>
			{preview ? (
				<EmptyState
					title={t("projects.projectsaremanagedinthe")}
					description="Open Agents Manager on your desktop to register a folder and inspect its agent configuration."
				/>
			) : (
				<>
					<Card>
						<CardContent className="p-4 sm:p-5">
							<form
								onSubmit={(event) => void add(event)}
								className="flex flex-wrap items-end gap-3"
							>
								<Field className="w-full min-w-0 gap-2 sm:flex-1">
									<FieldLabel htmlFor={pathInputId}>
										{t("projects.projectfolderpath")}
									</FieldLabel>
									<Input
										id={pathInputId}
										className="font-mono text-xs"
										value={path}
										onChange={(event) => setPath(event.target.value)}
										placeholder={t("projects.homeuserproject")}
										required
									/>
								</Field>
								<Button type="submit">
									<FolderPlus className="size-4" aria-hidden="true" />
									{t("projects.addproject")}
								</Button>
							</form>
						</CardContent>
					</Card>
					{error && (
						<ErrorState
							title={t("projects.couldnotcompleteprojectoperation")}
							message={error}
						/>
					)}
					{loading ? (
						<LoadingState message="Loading projects…" />
					) : items.length === 0 ? (
						!error && (
							<EmptyState
								title={t("projects.noprojectsregisteredyet")}
								description="Add a folder to browse its agent configuration."
								className="border-dashed bg-background"
							/>
						)
					) : (
						<SectionCard
							title={t("projects.registeredprojects")}
							meta={`${items.length} ${items.length === 1 ? "project" : "projects"}`}
							flush
						>
							<ul
								aria-label={t("projects.registeredprojects")}
								className="divide-y divide-border border-t border-border"
							>
								{items.map((item) => (
									<li key={item.id}>
										<ListRow
											leading={
												<span className="grid size-9 shrink-0 place-items-center rounded-md bg-selection text-selection-foreground">
													<FolderOpen className="size-4" aria-hidden="true" />
												</span>
											}
											title={<span className="wrap-anywhere">{item.name}</span>}
											description={
												<span className="font-mono wrap-anywhere">
													{item.rootPath}
												</span>
											}
											meta={
												!item.available ? (
													<Badge variant="muted">
														{i18n.t("accounts.status.unavailable")}
													</Badge>
												) : undefined
											}
											actions={
												<Button
													variant="outline"
													size="sm"
													onClick={() => void remove(item.id)}
													aria-label={`Remove from list: ${item.name}`}
												>
													{i18n.t("projects.removefromlist")}
												</Button>
											}
										/>
										{item.available && (
											<nav
												aria-label={`Agents in ${item.name}`}
												className="flex flex-wrap gap-2 px-4 pb-3 sm:px-6"
											>
												{(
													[
														["claude-code", "Claude Code"],
														["codex", "Codex"],
														["antigravity", "Antigravity"],
													] as const
												).map(([kind, name]) => (
													<Button
														key={kind}
														variant="outline"
														size="sm"
														asChild
													>
														<Link
															to="/projects/$projectId/agents/$agentKind"
															params={{ projectId: item.id, agentKind: kind }}
														>
															{name}
															<ArrowUpRight
																className="size-3 text-muted-foreground"
																aria-hidden="true"
															/>
														</Link>
													</Button>
												))}
											</nav>
										)}
									</li>
								))}
							</ul>
						</SectionCard>
					)}
				</>
			)}
		</PageShell>
	);
}
