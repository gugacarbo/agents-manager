import { type ReactNode, useEffect, useRef, useState } from "react";
import { ConfirmDialog } from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	environments,
	type SshEnvironment,
	type SshInventory,
} from "@/lib/ipc/environments";
import { ConnectionForm } from "./ConnectionForm";
import { RemoteInventoryPanel } from "./RemoteInventoryPanel";

function EnvironmentItem({
	item,
	paused,
	onEdit,
	onRemove,
}: {
	item: SshEnvironment;
	paused: boolean;
	onEdit: () => void;
	onRemove: () => void;
}) {
	const [inventory, setInventory] = useState<SshInventory | null>(null);
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(false);
	const [version, setVersion] = useState(0);
	useEffect(() => {
		void version;
		if (paused) {
			setInventory(null);
			setLoading(false);
			return;
		}
		let live = true;
		setInventory(null);
		setError("");
		setLoading(true);
		environments
			.inspect(item.id)
			.then((value) => {
				if (live) setInventory(value);
			})
			.catch((err) => {
				if (live) setError(environments.message(err));
			})
			.finally(() => {
				if (live) setLoading(false);
			});
		return () => {
			live = false;
		};
	}, [item, paused, version]);
	return (
		<li>
			<RemoteInventoryPanel
				selected={item}
				inventory={inventory}
				loading={loading}
				error={error}
				formOpen={paused}
				onEdit={onEdit}
				onRemove={onRemove}
				onRefresh={() => setVersion((value) => value + 1)}
			/>
		</li>
	);
}

export function EnvironmentSwitcher({ children }: { children: ReactNode }) {
	const [items, setItems] = useState<SshEnvironment[]>([]);
	const [listLoading, setListLoading] = useState(true);
	const [form, setForm] = useState<SshEnvironment | "new" | null>(null);
	const [removing, setRemoving] = useState<SshEnvironment | null>(null);
	const [error, setError] = useState("");
	const listSequence = useRef(0);
	useEffect(() => {
		let live = true;
		const token = listSequence.current;
		environments
			.list()
			.then((value) => {
				if (live && token === listSequence.current) {
					setItems(value);
					setListLoading(false);
				}
			})
			.catch((err) => {
				if (live && token === listSequence.current) {
					setError(environments.message(err));
					setListLoading(false);
				}
			});
		return () => {
			live = false;
		};
	}, []);
	async function remove() {
		if (!removing) return;
		const id = removing.id;
		listSequence.current++;
		try {
			await environments.remove(id);
			setItems((old) => old.filter((item) => item.id !== id));
			setRemoving(null);
			setError("");
		} catch (err) {
			setError(environments.message(err));
			setRemoving(null);
		}
	}
	return (
		<div className="space-y-4">
			<div className="flex flex-wrap items-center justify-between gap-3">
				<h2
					id="environments-heading"
					className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
				>
					Environments
				</h2>
				<Button variant="outline" onClick={() => setForm("new")}>
					Add SSH environment
				</Button>
			</div>
			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
			{listLoading ? (
				<p role="status" className="text-sm text-muted-foreground">
					Loading environments…
				</p>
			) : items.length === 0 && !error ? (
				<p className="text-sm text-muted-foreground">
					No SSH environments added yet.
				</p>
			) : (
				<ul aria-label="Environments" className="space-y-4">
					{items.map((item) => (
						<EnvironmentItem
							key={item.id}
							item={item}
							paused={
								(form !== null && form !== "new" && form.id === item.id) ||
								removing?.id === item.id
							}
							onEdit={() => setForm(item)}
							onRemove={() => setRemoving(item)}
						/>
					))}
				</ul>
			)}
			{removing && (
				<ConfirmDialog
					open
					onOpenChange={(open) => {
						if (!open) setRemoving(null);
					}}
					title="Remove SSH environment?"
					description={`Remove ${removing.name} from this app? The server will not be changed.`}
					confirmLabel="Confirm removal"
					variant="destructive"
					onConfirm={() => void remove()}
				/>
			)}
			{form && (
				<ConnectionForm
					key={form === "new" ? "new" : form.id}
					initial={form === "new" ? null : form}
					onClose={() => setForm(null)}
					onChange={() => {}}
					onSaved={(item) => {
						listSequence.current++;
						setListLoading(false);
						setItems((old) => [
							...old.filter((value) => value.id !== item.id),
							item,
						]);
						setForm(null);
						setError("");
					}}
				/>
			)}
			{children}
		</div>
	);
}
