import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type { LibraryItem } from "@/lib/ipc/library";
import { DeleteConfirmation } from "./DeleteConfirmation";
import { LibraryVersions } from "./LibraryVersions";
import { LinkedTargets } from "./LinkedTargets";
import { formatAgentLabel, getCategoryLabelKey } from "./library-import-utils";
import { SyncDestinations } from "./SyncDestinations";
import { SyncPreviewList } from "./SyncPreviewList";
import { useLibrarySync } from "./use-library-sync";

interface LibrarySyncProps {
	item: LibraryItem;
	sourceIsSsh?: boolean;
	sshEnvs?: SshEnvironment[];
	onEdit: () => void;
	onRefresh: () => Promise<void>;
	onClose: () => void;
}

export function LibrarySync({
	item,
	sourceIsSsh = false,
	sshEnvs,
	onEdit,
	onRefresh,
	onClose,
}: LibrarySyncProps) {
	const { t } = useTranslation();
	const sync = useLibrarySync({ item, sshEnvs, onRefresh, onClose });
	// A preview warning that a target already exists under the symlink
	// strategy blocks Apply: the user must explicitly choose copy (and
	// re-preview) instead of any automatic write fallback.
	const hasBlockingPreviewWarning = sync.preview?.some((value) =>
		value.warnings.some((warning) =>
			warning.includes("Target exists; choose copy explicitly"),
		),
	);

	return (
		<section aria-label={t("library.libraryitem")} className="space-y-4">
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div className="min-w-0 space-y-1">
					<div className="flex flex-wrap items-center gap-2">
						<h2 className="font-semibold">{item.name}</h2>
						<Badge variant="muted">
							{t(getCategoryLabelKey(item.category))}
						</Badge>
						{item.agent ? (
							<Badge variant="default">{formatAgentLabel(item.agent)}</Badge>
						) : null}
						{item.sourceMissing ? (
							<Badge className="bg-destructive/15 text-destructive ring-destructive/30">
								{t("library.missingsource")}
							</Badge>
						) : null}
					</div>
					<p className="break-all text-xs text-muted-foreground">
						{item.sourcePath}
					</p>
				</div>
				<ButtonGroup>
					{item.sourceMissing ? null : (
						<Button variant="outline" size="sm" onClick={onEdit}>
							{t("library.edititem")}
						</Button>
					)}
					{sourceIsSsh || !sync.current ? null : (
						<LibraryVersions item={item} current={sync.current} />
					)}
					<Button
						variant="outline"
						size="sm"
						onClick={() => sync.setDeleting(!sync.deleting)}
					>
						{t("library.deleteitem")}
					</Button>
				</ButtonGroup>
			</div>
			<DeleteConfirmation
				item={item}
				open={sync.deleting}
				onOpenChange={sync.setDeleting}
				onConfirm={() => void sync.remove()}
			/>
			{item.sourceMissing ? (
				<Alert variant="destructive">
					<AlertDescription>
						{t("library.missingsourcedescription")}
					</AlertDescription>
				</Alert>
			) : (
				<>
					<LinkedTargets
						item={item}
						sshEnvs={sync.resolvedSshEnvs}
						busy={sync.busy}
						onInspect={(selection) => {
							sync.setTargets(selection);
							sync.setPreview(null);
						}}
						onUnlink={(path, sshEnvId) => void sync.unlink(path, sshEnvId)}
					/>
					<SyncDestinations
						category={item.category}
						itemAgent={item.agent ?? null}
						sourceIsSsh={sourceIsSsh}
						busy={sync.busy}
						projectList={sync.projectList}
						sshEnvs={sync.resolvedSshEnvs}
						targets={sync.targets}
						onToggle={sync.toggle}
						onCopyChange={sync.setCopyForTarget}
					/>
				</>
			)}
			{sync.error ? (
				<Alert variant="destructive">
					<AlertDescription>{sync.error}</AlertDescription>
				</Alert>
			) : null}
			{item.sourceMissing ? null : (
				<div className="flex flex-wrap gap-2">
					<Button
						variant="outline"
						disabled={sync.busy || sync.targets.length === 0}
						onClick={() => void sync.inspect()}
					>
						{t("library.previewsync")}
					</Button>
					{sync.preview ? (
						<Button
							variant="outline"
							disabled={
								sync.busy ||
								hasBlockingPreviewWarning ||
								!sync.preview.some((value) => value.changed)
							}
							onClick={() => void sync.apply()}
						>
							{t("library.applysync")}
						</Button>
					) : null}
				</div>
			)}
			{sync.preview ? (
				<SyncPreviewList items={sync.preview} sshEnvs={sync.resolvedSshEnvs} />
			) : null}
			{sync.results.length > 0 ? (
				<ul role="status" className="space-y-1 text-sm">
					{sync.results.map((result) => (
						<li key={result}>{result}</li>
					))}
				</ul>
			) : null}
		</section>
	);
}
