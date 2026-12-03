import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
	AlertDialog,
	AlertDialogAction,
	AlertDialogCancel,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	environments,
	type SshEnvironment,
	type SshInventory,
} from "@/lib/environments";
import { ConnectionForm } from "./ConnectionForm";
import { RemoteInventoryPanel } from "./RemoteInventoryPanel";
export function EnvironmentSwitcher({ children }: { children: ReactNode }) {
	const environmentSelectId = useId();
	const [items, setItems] = useState<SshEnvironment[]>([]);
	const [active, setActive] = useState("local");
	const [form, setForm] = useState<SshEnvironment | "new" | null>(null);
	const [inventory, setInventory] = useState<SshInventory | null>(null);
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(false);
	const [version, setVersion] = useState(0);
	const [confirmRemove, setConfirmRemove] = useState(false);
	const sequence = useRef(0);
	const listSequence = useRef(0);
	useEffect(() => {
		let live = true;
		const listToken = listSequence.current;
		environments
			.list()
			.then((value) => {
				if (live && listToken === listSequence.current) setItems(value);
			})
			.catch((err) => {
				if (live && listToken === listSequence.current)
					setError(environments.message(err));
			});
		return () => {
			live = false;
		};
	}, []);
	useEffect(() => {
		void version;
		if (active === "local" || form !== null) return;
		const token = ++sequence.current;
		setInventory(null);
		setError("");
		setLoading(true);
		environments
			.inspect(active)
			.then((value) => {
				if (token === sequence.current) setInventory(value);
			})
			.catch((err) => {
				if (token === sequence.current) setError(environments.message(err));
			})
			.finally(() => {
				if (token === sequence.current) setLoading(false);
			});
		return () => {
			sequence.current++;
		};
	}, [active, version, form]);
	function switchTo(id: string) {
		sequence.current++;
		setActive(id);
		setForm(null);
		setInventory(null);
		setError("");
		setLoading(false);
		setConfirmRemove(false);
	}
	const selected = items.find((item) => item.id === active);
	async function remove() {
		if (!selected) return;
		const id = selected.id;
		const token = ++sequence.current;
		listSequence.current++;
		setInventory(null);
		setLoading(false);
		try {
			await environments.remove(id);
			setItems((old) => old.filter((item) => item.id !== id));
			setActive((current) => (current === id ? "local" : current));
			if (token === sequence.current) {
				setForm(null);
				setConfirmRemove(false);
				setError("");
			}
		} catch (err) {
			if (token === sequence.current) setError(environments.message(err));
		}
	}
	return (
		<div className="space-y-4">
			<div className="flex flex-wrap items-end gap-2 rounded-lg border border-border bg-card p-3">
				<div className="min-w-48 flex-1 space-y-1.5">
					<Label htmlFor={environmentSelectId}>Environment</Label>
					<Select value={active} onValueChange={switchTo}>
						<SelectTrigger id={environmentSelectId} className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							<SelectItem value="local">Local</SelectItem>
							{items.map((item) => (
								<SelectItem key={item.id} value={item.id}>
									{item.name}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</div>
				<Button
					variant="outline"
					onClick={() => {
						sequence.current++;
						setForm("new");
						setInventory(null);
						setLoading(false);
					}}
				>
					Add SSH environment
				</Button>
				{selected && (
					<>
						<Button
							variant="outline"
							onClick={() => {
								sequence.current++;
								setInventory(null);
								setLoading(false);
								setForm(selected);
							}}
						>
							Edit environment
						</Button>
						<Button
							variant="outline"
							onClick={() => setConfirmRemove(!confirmRemove)}
						>
							Remove environment
						</Button>
					</>
				)}
			</div>
			{selected && (
				<AlertDialog open={confirmRemove} onOpenChange={setConfirmRemove}>
					<AlertDialogContent>
						<AlertDialogHeader>
							<AlertDialogTitle>Remove SSH environment?</AlertDialogTitle>
							<AlertDialogDescription>
								Remove {selected.name} from this app? The server will not be
								changed.
							</AlertDialogDescription>
						</AlertDialogHeader>
						<AlertDialogFooter>
							<AlertDialogCancel>Cancel</AlertDialogCancel>
							<AlertDialogAction
								variant="destructive"
								onClick={() => void remove()}
							>
								Confirm removal
							</AlertDialogAction>
						</AlertDialogFooter>
					</AlertDialogContent>
				</AlertDialog>
			)}
			{form && (
				<ConnectionForm
					key={form === "new" ? "new" : form.id}
					initial={form === "new" ? null : form}
					onClose={() => {
						setForm(null);
						setVersion((value) => value + 1);
					}}
					onChange={() => {
						sequence.current++;
						setInventory(null);
						setLoading(false);
					}}
					onSaved={(item) => {
						listSequence.current++;
						sequence.current++;
						setItems((old) => [
							...old.filter((value) => value.id !== item.id),
							item,
						]);
						setForm(null);
						setActive(item.id);
						setVersion((value) => value + 1);
						setError("");
					}}
				/>
			)}
			{active === "local" ? (
				children
			) : (
				<RemoteInventoryPanel
					environmentId={active}
					selected={selected}
					inventory={inventory}
					loading={loading}
					error={error}
					formOpen={!!form}
					onRefresh={() => setVersion((value) => value + 1)}
				/>
			)}
			{active === "local" && error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}
		</div>
	);
}
