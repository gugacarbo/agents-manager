import { useCallback, useEffect, useState } from "react";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	PageHeader,
} from "@/components/patterns";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { type LibraryItem, library } from "@/lib/library";
import { LibraryEditor } from "./LibraryEditor";
import { LibraryImportPanel } from "./LibraryImportPanel";
import { LibrarySync } from "./LibrarySync";
export function LibraryPage() {
	const [items, setItems] = useState<LibraryItem[]>([]);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState("");
	const [selected, setSelected] = useState<LibraryItem | null>(null);
	const [editing, setEditing] = useState(false);
	const [importing, setImporting] = useState(false);
	const refresh = useCallback(async () => {
		try {
			const next = await library.list();
			setItems(next);
			setSelected((old) =>
				old ? (next.find((item) => item.id === old.id) ?? null) : null,
			);
			setError("");
		} catch (err) {
			setError(library.message(err));
		} finally {
			setLoading(false);
		}
	}, []);
	useEffect(() => {
		void refresh();
	}, [refresh]);
	return (
		<div className="space-y-5">
			<PageHeader
				title="Library"
				description="Optionally reuse configuration across agents and projects."
				actions={
					<div className="flex flex-wrap gap-2">
						<Button
							variant="outline"
							onClick={() => {
								setSelected(null);
								setEditing(false);
								setImporting(true);
							}}
						>
							Import from agents
						</Button>
						<Button
							onClick={() => {
								setSelected(null);
								setImporting(false);
								setEditing(true);
							}}
						>
							Create item
						</Button>
					</div>
				}
			/>
			{error && <ErrorState title="Could not load library" message={error} />}
			{loading ? (
				<LoadingState message="Loading library…" />
			) : items.length === 0 ? (
				<EmptyState
					title="No library items yet."
					description="Create an item or promote a native configuration to get started."
				/>
			) : (
				<ul className="divide-y divide-border rounded-lg border border-border bg-card">
					{items.map((item) => (
						<li
							key={item.id}
							className="flex flex-wrap items-center justify-between gap-2 p-3"
						>
							<div className="space-y-1">
								<div className="flex items-center gap-2">
									<p className="font-medium">{item.name}</p>
									<Badge variant="muted">{item.category}</Badge>
								</div>
								<p className="text-xs text-muted-foreground">
									{item.sourcePath}
								</p>
							</div>
							<Button
								variant="outline"
								onClick={() => {
									setSelected(item);
									setEditing(false);
									setImporting(false);
								}}
							>
								Open {item.name}
							</Button>
						</li>
					))}
				</ul>
			)}
			{importing ? (
				<LibraryImportPanel
					onClose={() => setImporting(false)}
					onImported={refresh}
				/>
			) : editing ? (
				<LibraryEditor
					key={selected?.id ?? "new"}
					item={selected}
					onClose={() => setEditing(false)}
					onSaved={async () => {
						setEditing(false);
						await refresh();
					}}
				/>
			) : (
				selected && (
					<LibrarySync
						key={selected.id}
						item={selected}
						onEdit={() => setEditing(true)}
						onRefresh={refresh}
						onClose={() => setSelected(null)}
					/>
				)
			)}
		</div>
	);
}
