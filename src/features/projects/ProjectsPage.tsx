import { FolderOpen, FolderPlus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { Project } from "@/lib/ipc/projects";
import { ProjectAddDialog } from "./ProjectAddDialog";
import { ProjectsWorkspace } from "./ProjectsWorkspace";
import { useProjectsPage } from "./use-projects-page";

export function ProjectsPage({ preview = false }: { preview?: boolean }) {
	const { t } = useTranslation();
	const [adding, setAdding] = useState(false);
	const [selectedId, setSelectedId] = useState<string | null>(null);
	const [removing, setRemoving] = useState<Project | null>(null);
	const [search, setSearch] = useState("");
	const {
		items,
		path,
		setPath,
		clearError,
		error,
		retry,
		loading,
		pending,
		highlightedId,
		add,
		remove,
		removeError,
		clearRemoveError,
	} = useProjectsPage(preview, () => {
		setAdding(false);
		setSelectedId(null);
		setSearch("");
	});
	const selected =
		items.find((item) => item.id === selectedId) ??
		items.find((item) => item.id === highlightedId) ??
		items[0];

	function openAdd() {
		clearError();
		setPath("");
		setAdding(true);
	}

	return (
		<PageShell
			width="wide"
			title={t("projects.projects")}
			description={t("projects.registerfoldersdescription")}
			actions={
				!preview && (
					<Button onClick={openAdd} disabled={pending}>
						<FolderPlus aria-hidden="true" />
						{t("projects.addproject")}
					</Button>
				)
			}
		>
			{preview ? (
				<EmptyState
					title={t("projects.projectsaremanagedinthe")}
					description={t("projects.previewdescription")}
				/>
			) : loading ? (
				<LoadingState message={t("projects.loadingprojects")} />
			) : (
				<>
					{error && !adding && (
						<ErrorState
							title={t("projects.couldnotcompleteprojectoperation")}
							message={error}
							action={
								<Button variant="outline" onClick={retry}>
									{t("mcps.tryagain")}
								</Button>
							}
						/>
					)}
					{selected ? (
						<ProjectsWorkspace
							items={items}
							selected={selected}
							onSelect={setSelectedId}
							onRemove={(id) => {
								clearRemoveError();
								setRemoving(items.find((item) => item.id === id) ?? null);
							}}
							search={search}
							onSearch={setSearch}
							pending={pending}
						/>
					) : (
						!error && (
							<div className="flex min-h-40 items-center gap-4 rounded-xl border border-dashed border-border bg-card p-6">
								<span className="grid size-12 shrink-0 place-items-center rounded-lg border border-border bg-background text-muted-foreground">
									<FolderOpen className="size-6" aria-hidden="true" />
								</span>
								<EmptyState
									title={t("projects.noprojectsregisteredyet")}
									description={t("projects.addfolderdescription")}
									className="min-w-0 border-0 bg-transparent p-0 md:p-0"
								/>
							</div>
						)
					)}
				</>
			)}
			<ProjectAddDialog
				open={adding}
				onOpenChange={(open) => {
					if (!pending) {
						setAdding(open);
						clearError();
					}
				}}
				path={path}
				onPathChange={setPath}
				onSubmit={add}
				pending={pending}
				error={adding ? error : ""}
			/>
			<ConfirmDialog
				open={Boolean(removing)}
				onOpenChange={(open) => {
					if (!open) setRemoving(null);
				}}
				title={t("projects.removetitle")}
				description={t("projects.removeconfirmation", {
					name: removing?.name ?? "",
				})}
				confirmLabel={t("projects.removefromlist")}
				cancelLabel={t("accounts.common.cancel")}
				variant="destructive"
				keepOpenOnConfirm
				pending={pending}
				error={removeError}
				onConfirm={() => {
					if (removing)
						void remove(removing.id).then((success) => {
							if (success) setRemoving(null);
						});
				}}
			/>
		</PageShell>
	);
}
