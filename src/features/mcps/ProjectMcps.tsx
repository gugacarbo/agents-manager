import { useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { ErrorState, LoadingState } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { configs } from "@/lib/ipc/configs";
import { libraryItemsQueryKey } from "@/lib/ipc/library";
import { McpChangeReview } from "./McpChangeReview";
import { buildCatalog } from "./mcp-data";
import {
	loadMcpLibrary,
	mcpLibraryQueryKey,
	rawServer,
	saveToLibrary,
} from "./mcp-library";
import { ProjectMcpEditor } from "./ProjectMcpEditor";
import { ProjectMcpPromotionDialog } from "./ProjectMcpPromotionDialog";
import { ProjectMcpRow } from "./ProjectMcpRow";
import { useMcps } from "./use-mcps";
import { useProjectMcpGlobalToggle } from "./use-project-mcp-global-toggle";

export function ProjectMcps({ projectId }: { projectId: string }) {
	const { t } = useTranslation();
	const mcps = useMcps();
	const queryClient = useQueryClient();
	const [editor, setEditor] = useState<string | null | undefined>(undefined);
	const [confirmation, setConfirmation] = useState<{
		action: "remove" | "promote";
		name: string;
	} | null>(null);
	const [promoting, setPromoting] = useState(false);
	const [promotionError, setPromotionError] = useState("");
	const destinations = (mcps.snapshot?.destinations ?? []).filter(
		(item) => item.scope === "project" && item.projectId === projectId,
	);
	const catalog = buildCatalog(destinations, mcps.library);
	const entry = catalog.find((item) => item.name === editor) ?? null;
	const source = catalog.find((item) => item.name === confirmation?.name)
		?.locations[0];

	const globalSwitch = useProjectMcpGlobalToggle(mcps, projectId, destinations);
	const [removeFailed, setRemoveFailed] = useState(false);

	async function confirmAction() {
		if (!confirmation) return;
		if (confirmation.action === "remove") {
			if (await mcps.removeGlobal(confirmation.name, projectId))
				setConfirmation(null);
			else setRemoveFailed(true);
			return;
		}
		if (!source) return;
		setPromoting(true);
		setPromotionError("");
		try {
			const library = await loadMcpLibrary();
			const existing = library.find(
				(item) => item.server.name === confirmation.name,
			);
			const known = catalog.find(
				(item) => item.name === confirmation.name,
			)?.library;
			if (existing && existing.itemId !== known?.itemId) {
				void queryClient.invalidateQueries({ queryKey: mcpLibraryQueryKey });
				throw new Error(
					t("projects.libraryconflict", { name: existing.server.name }),
				);
			}
			await saveToLibrary(
				source.server,
				rawServer(source.destination, source.server.name),
				existing?.itemId,
			);
			await Promise.all([
				queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey }),
				queryClient.invalidateQueries({ queryKey: mcpLibraryQueryKey }),
			]);
			toast.success(t("configs.addedtolibrary"));
			setConfirmation(null);
		} catch (error) {
			setPromotionError(configs.message(error));
			setConfirmation(null);
		} finally {
			setPromoting(false);
		}
	}

	return (
		<section
			className="space-y-3 border-t border-border pt-5"
			aria-label={t("mcps.title")}
		>
			<header className="space-y-2">
				<div className="flex flex-wrap items-center justify-between gap-2">
					<h3 className="text-sm font-semibold">{t("mcps.title")}</h3>
					<Button
						variant="outline"
						size="sm"
						disabled={!destinations.length || mcps.pending}
						onClick={() => setEditor(null)}
					>
						<Plus aria-hidden="true" />
						{t("mcps.addserver")}
					</Button>
				</div>
				<p className="text-xs text-muted-foreground">
					{t("projects.mcpdescription")}
				</p>
			</header>
			{mcps.loading ? (
				<LoadingState message={t("mcps.loading")} />
			) : mcps.error ? (
				<ErrorState
					message={mcps.error}
					action={
						<Button variant="outline" onClick={mcps.retry}>
							{t("mcps.tryagain")}
						</Button>
					}
				/>
			) : destinations.length === 0 ? (
				<p className="text-sm text-muted-foreground">
					{t("mcps.noinstalledagentshint")}
				</p>
			) : catalog.length === 0 ? (
				<p className="text-sm text-muted-foreground">{t("mcps.empty")}</p>
			) : (
				<ul className="divide-y divide-border border-y border-border">
					{catalog.map((item) => (
						<ProjectMcpRow
							key={item.name}
							entry={item}
							destinations={destinations}
							disabled={mcps.pending || promoting}
							busy={globalSwitch.busyName === item.name}
							onEdit={() => setEditor(item.name)}
							onPromote={() => {
								setPromotionError("");
								setConfirmation({ action: "promote", name: item.name });
							}}
							onRemove={() => {
								setPromotionError("");
								setRemoveFailed(false);
								setConfirmation({ action: "remove", name: item.name });
							}}
							onToggleAll={(enabled) => globalSwitch.toggle(item.name, enabled)}
						/>
					))}
				</ul>
			)}
			{mcps.libraryError && (
				<ErrorState
					message={mcps.libraryError}
					action={
						<Button variant="outline" onClick={mcps.retryLibrary}>
							{t("mcps.tryagain")}
						</Button>
					}
				/>
			)}
			{(mcps.actionError || promotionError) && (
				<ErrorState
					message={mcps.actionError || promotionError}
					action={
						mcps.conflict ? (
							<Button variant="outline" onClick={() => void mcps.reload()}>
								{t("mcps.reload")}
							</Button>
						) : undefined
					}
				/>
			)}
			{editor !== undefined && (editor === null || entry) && (
				<ProjectMcpEditor
					key={editor ?? "new"}
					entry={entry}
					names={catalog.map((item) => item.name)}
					destinations={destinations}
					projectId={projectId}
					mcps={mcps}
					onClose={() => setEditor(undefined)}
				/>
			)}
			{globalSwitch.review && (
				<McpChangeReview
					changes={globalSwitch.review.paths.map((path) => ({
						path,
						operation: "remove",
					}))}
					chooseCopy
					pending={mcps.pending}
					error={globalSwitch.failed ? mcps.actionError : undefined}
					onClose={globalSwitch.close}
					onConfirm={globalSwitch.confirm}
				/>
			)}
			{confirmation?.action === "remove" && (
				<McpChangeReview
					changes={(
						catalog.find((item) => item.name === confirmation.name)
							?.locations ?? []
					).map(({ destination }) => ({
						path: destination.path,
						operation: "remove",
					}))}
					pending={mcps.pending}
					error={removeFailed ? mcps.actionError : undefined}
					onClose={() => setConfirmation(null)}
					onConfirm={() => void confirmAction()}
				/>
			)}
			{confirmation?.action === "promote" && (
				<ProjectMcpPromotionDialog
					name={confirmation.name}
					replacing={Boolean(
						catalog.find((item) => item.name === confirmation.name)?.library,
					)}
					pending={mcps.pending || promoting}
					onClose={() => setConfirmation(null)}
					onConfirm={() => void confirmAction()}
				/>
			)}
		</section>
	);
}
