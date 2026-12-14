import { Link } from "@tanstack/react-router";
import { ArrowUpRight, FolderOpen, FolderPlus } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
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
import { useProjectsPage } from "./use-projects-page";

export function ProjectsPage({ preview = false }: { preview?: boolean }) {
	const { t } = useTranslation();
	const pathInputId = useId();
	const {
		items,
		path,
		setPath,
		error,
		loading,
		pending,
		highlightedId,
		add,
		remove,
	} = useProjectsPage(preview);
	return (
		<PageShell
			title={t("projects.projects")}
			description={t("projects.registerfoldersdescription")}
		>
			{preview ? (
				<EmptyState
					title={t("projects.projectsaremanagedinthe")}
					description={t("projects.previewdescription")}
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
										disabled={pending}
										required
									/>
								</Field>
								<Button type="submit" disabled={pending}>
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
						<LoadingState message={t("projects.loadingprojects")} />
					) : items.length === 0 ? (
						!error && (
							<EmptyState
								title={t("projects.noprojectsregisteredyet")}
								description={t("projects.addfolderdescription")}
								className="border-dashed bg-background"
							/>
						)
					) : (
						<SectionCard
							title={t("projects.registeredprojects")}
							meta={t("projects.projectcount", { count: items.length })}
							flush
						>
							<ul
								aria-label={t("projects.registeredprojects")}
								className="divide-y divide-border border-t border-border"
							>
								{items.map((item) => (
									<li
										key={item.id}
										data-highlighted={highlightedId === item.id || undefined}
										className={
											highlightedId === item.id
												? "bg-selection text-selection-foreground"
												: undefined
										}
									>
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
													disabled={pending}
													onClick={() => void remove(item.id)}
													aria-label={t("projects.removefromlistaria", {
														name: item.name,
													})}
												>
													{i18n.t("projects.removefromlist")}
												</Button>
											}
										/>
										{item.available && (
											<nav
												aria-label={t("projects.agentsin", { name: item.name })}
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
