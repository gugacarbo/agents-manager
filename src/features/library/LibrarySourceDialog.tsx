import { useEffect, useId, useState } from "react";
import { toast } from "sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import type { SshEnvironment } from "@/lib/ipc/environments";
import {
	type LibrarySourceConfig,
	type LibrarySourceKind,
	library,
} from "@/lib/ipc/library";

interface LibrarySourceDialogProps {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	source: LibrarySourceConfig | null;
	sshEnvs: SshEnvironment[];
	onSaved: () => Promise<void>;
}

export function LibrarySourceDialog({
	open,
	onOpenChange,
	source,
	sshEnvs,
	onSaved,
}: LibrarySourceDialogProps) {
	const id = useId();
	const [kind, setKind] = useState<LibrarySourceKind>("local");
	const [localPath, setLocalPath] = useState("");
	const [sshEnvId, setSshEnvId] = useState("");
	const [remotePath, setRemotePath] = useState("");
	const [saving, setSaving] = useState(false);
	const [error, setError] = useState("");

	useEffect(() => {
		if (!open) return;
		setKind(source?.kind ?? "local");
		setLocalPath(source?.localPath ?? "");
		setSshEnvId(source?.sshEnvId ?? sshEnvs[0]?.id ?? "");
		setRemotePath(source?.remotePath ?? "");
		setError("");
	}, [open, source, sshEnvs]);

	async function handleSave() {
		if (kind === "ssh") {
			if (!sshEnvId) {
				setError("Select an SSH environment.");
				return;
			}
			if (!remotePath.trim()) {
				setError("Enter a remote directory path.");
				return;
			}
		}

		setSaving(true);
		setError("");
		try {
			await library.setSource(
				kind === "local"
					? {
							kind: "local",
							localPath: localPath.trim() || null,
						}
					: {
							kind: "ssh",
							sshEnvId,
							remotePath: remotePath.trim(),
						},
			);
			await onSaved();
			toast.success("Library source updated.");
			onOpenChange(false);
		} catch (err) {
			setError(library.message(err));
		} finally {
			setSaving(false);
		}
	}

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Library source</DialogTitle>
					<DialogDescription>
						Choose a local folder or SSH directory for shared library items.
					</DialogDescription>
				</DialogHeader>

				<Tabs
					value={kind}
					onValueChange={(value) => {
						setKind(value as LibrarySourceKind);
						setError("");
					}}
				>
					<TabsList className="w-full">
						<TabsTrigger value="local">Local directory</TabsTrigger>
						<TabsTrigger value="ssh">SSH directory</TabsTrigger>
					</TabsList>

					<TabsContent value="local" className="space-y-3 pt-2">
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-local-path`}>Local directory path</Label>
							<Input
								id={`${id}-local-path`}
								placeholder="/home/user/agent-configs"
								value={localPath}
								onChange={(e) => setLocalPath(e.target.value)}
							/>
						</div>
						<p className="text-xs text-muted-foreground">
							Leave blank to use the default directory. Machine-local sync state
							and backups stay in app storage (Git-friendly).
						</p>
					</TabsContent>

					<TabsContent value="ssh" className="space-y-3 pt-2">
						{sshEnvs.length === 0 ? (
							<p className="text-xs text-muted-foreground">
								No SSH environments registered yet. Add one in Environments to
								connect a remote library folder.
							</p>
						) : null}
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-ssh-env`}>SSH environment</Label>
							<Select
								disabled={sshEnvs.length === 0}
								value={sshEnvId}
								onValueChange={setSshEnvId}
							>
								<SelectTrigger id={`${id}-ssh-env`} className="w-full">
									<SelectValue placeholder="Select an SSH environment" />
								</SelectTrigger>
								<SelectContent>
									{sshEnvs.map((env) => (
										<SelectItem key={env.id} value={env.id}>
											{env.name}
										</SelectItem>
									))}
								</SelectContent>
							</Select>
						</div>
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-remote-path`}>Remote directory path</Label>
							<Input
								id={`${id}-remote-path`}
								placeholder="~/agent-configs"
								value={remotePath}
								onChange={(e) => setRemotePath(e.target.value)}
							/>
						</div>
					</TabsContent>
				</Tabs>

				{error ? (
					<Alert variant="destructive">
						<AlertDescription>{error}</AlertDescription>
					</Alert>
				) : null}

				<DialogFooter>
					<Button
						variant="outline"
						disabled={saving}
						onClick={() => onOpenChange(false)}
					>
						Cancel
					</Button>
					<Button disabled={saving} onClick={() => void handleSave()}>
						{saving ? "Saving…" : "Save source"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
