import { useEffect, useState } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ButtonGroup } from "@/components/ui/button-group";
import {
	type LibraryItem,
	library,
	type SyncPreview,
	type SyncSelection,
} from "@/lib/library";
import { type Project, projects } from "@/lib/projects";
import { DeleteConfirmation } from "./DeleteConfirmation";
import { LinkedTargets } from "./LinkedTargets";
import { SyncDestinations, selectionKey } from "./SyncDestinations";
import { SyncPreviewList } from "./SyncPreviewList";

export function LibrarySync({
	item,
	onEdit,
	onRefresh,
	onClose,
}: {
	item: LibraryItem;
	onEdit: () => void;
	onRefresh: () => Promise<void>;
	onClose: () => void;
}) {
	const [projectList, setProjectList] = useState<Project[]>([]);
	const [targets, setTargets] = useState<SyncSelection[]>([]);
	const [preview, setPreview] = useState<SyncPreview[] | null>(null);
	const [error, setError] = useState("");
	const [results, setResults] = useState<string[]>([]);
	const [deleting, setDeleting] = useState(false);
	const [busy, setBusy] = useState(false);
	useEffect(() => {
		projects
			.list()
			.then(setProjectList)
			.catch((err) => setError(library.message(err)));
	}, []);
	function toggle(option: SyncSelection) {
		setTargets((old) =>
			old.some((value) => selectionKey(value) === selectionKey(option))
				? old.filter((value) => selectionKey(value) !== selectionKey(option))
				: [...old, option],
		);
		setPreview(null);
		setResults([]);
	}
	async function inspect() {
		setBusy(true);
		try {
			const result = await library.preview(item.id, targets);
			if (
				result.length !== targets.length ||
				result.some(
					(value, index) =>
						value.agent !== targets[index]?.agent ||
						value.scope !== targets[index]?.scope,
				)
			)
				throw new Error(
					"The preview did not match the selected destinations. Please try again.",
				);
			setPreview(result);
			setError("");
		} catch (err) {
			setError(library.message(err));
		} finally {
			setBusy(false);
		}
	}
	async function apply() {
		if (!preview) return;
		setBusy(true);
		try {
			const output = await library.apply(
				item.id,
				targets.map((selection, index) => {
					const item = preview[index];
					if (!item) throw new Error("Missing preview for destination.");
					return { selection, expectedSha256: item.expectedSha256 };
				}),
			);
			setResults(
				output.map(
					(result) =>
						`${result.targetPath}: ${result.applied ? `Applied (${result.strategyUsed})` : `Failed: ${library.message(result.error)}`}`,
				),
			);
			setPreview(null);
			await onRefresh();
		} catch (err) {
			setError(library.message(err));
		} finally {
			setBusy(false);
		}
	}
	async function unlink(path: string) {
		try {
			await library.unlink(item.id, path);
			await onRefresh();
		} catch (err) {
			setError(library.message(err));
		}
	}
	async function remove() {
		try {
			await library.delete(item.id);
			await onRefresh();
			onClose();
		} catch (err) {
			setError(library.message(err));
		}
	}
	return (
		<section
			aria-label="Library item"
			className="space-y-4 rounded-lg border border-border bg-card p-4"
		>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div className="space-y-1">
					<div className="flex items-center gap-2">
						<h2 className="font-semibold">{item.name}</h2>
						<Badge variant="muted">{item.category}</Badge>
					</div>
					<p className="text-xs text-muted-foreground">{item.sourcePath}</p>
				</div>
				<ButtonGroup>
					<Button variant="outline" onClick={onEdit}>
						Edit item
					</Button>
					<Button variant="outline" onClick={() => setDeleting(!deleting)}>
						Delete item
					</Button>
				</ButtonGroup>
			</div>
			<DeleteConfirmation
				item={item}
				open={deleting}
				onOpenChange={setDeleting}
				onConfirm={() => void remove()}
			/>
			<LinkedTargets
				item={item}
				onInspect={(selection) => {
					setTargets(selection);
					setPreview(null);
				}}
				onUnlink={(path) => void unlink(path)}
			/>
			<SyncDestinations
				category={item.category}
				busy={busy}
				projectList={projectList}
				targets={targets}
				onToggle={toggle}
				onCopyChange={(option, copy) => {
					setTargets((old) =>
						old.map((value) =>
							selectionKey(value) === selectionKey(option)
								? { ...value, copy }
								: value,
						),
					);
					setPreview(null);
				}}
			/>
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			<Button
				disabled={busy || targets.length === 0}
				onClick={() => void inspect()}
			>
				Preview sync
			</Button>
			{preview && (
				<>
					<SyncPreviewList items={preview} />
					<Button
						disabled={busy || !preview.some((value) => value.changed)}
						onClick={() => void apply()}
					>
						Apply sync
					</Button>
				</>
			)}
			{results.length > 0 && (
				<ul role="status" className="space-y-1 text-sm">
					{results.map((result) => (
						<li key={result}>{result}</li>
					))}
				</ul>
			)}
		</section>
	);
}
