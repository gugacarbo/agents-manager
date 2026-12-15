import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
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
import { i18n } from "@/lib/i18n";
import type { SshEnvironment } from "@/lib/ipc/environments";
import {
	type LibrarySourceConfig,
	type LibrarySourceKind,
	library,
	libraryImportCandidatesQueryKey,
	libraryItemsQueryKey,
	librarySourceQueryKey,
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
	const { t } = useTranslation();
	const id = useId();
	const queryClient = useQueryClient();
	const [kind, setKind] = useState<LibrarySourceKind>("local");
	const [localPath, setLocalPath] = useState("");
	const [sshEnvId, setSshEnvId] = useState("");
	const [remotePath, setRemotePath] = useState("");
	const [error, setError] = useState("");
	const wasOpen = useRef(false);

	useEffect(() => {
		if (open && !wasOpen.current) {
			setKind(source?.kind ?? "local");
			setLocalPath(source?.localPath ?? "");
			setSshEnvId(source?.sshEnvId ?? sshEnvs[0]?.id ?? "");
			setRemotePath(source?.remotePath ?? "");
			setError("");
		}
		wasOpen.current = open;
	}, [open, source, sshEnvs]);

	const saveMutation = useMutation({
		mutationFn: (nextConfig: LibrarySourceConfig) =>
			library.setSource(nextConfig),
		onMutate: async (nextConfig) => {
			await queryClient.cancelQueries({ queryKey: librarySourceQueryKey });
			const previous = queryClient.getQueryData<LibrarySourceConfig>(
				librarySourceQueryKey,
			);
			queryClient.setQueryData<LibrarySourceConfig>(
				librarySourceQueryKey,
				nextConfig,
			);
			return { previous };
		},
		onError: (err, _variables, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(librarySourceQueryKey, context.previous);
			}
			setError(library.message(err));
		},
		onSuccess: async () => {
			await onSaved();
			toast.success(i18n.t("library.librarysourceupdated"));
			onOpenChange(false);
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: librarySourceQueryKey });
			void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
			void queryClient.invalidateQueries({ queryKey: ["library-item"] });
			void queryClient.invalidateQueries({
				queryKey: libraryImportCandidatesQueryKey,
			});
		},
	});

	const saving = saveMutation.isPending;

	function handleSave() {
		if (kind === "ssh") {
			if (!sshEnvId) {
				setError(t("library.selectansshenvironmentrequired"));
				return;
			}
			if (!remotePath.trim()) {
				setError(t("library.enteraremotedirectorypath"));
				return;
			}
		}

		setError("");
		saveMutation.mutate(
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
	}

	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{t("library.librarysource")}</DialogTitle>
					<DialogDescription>
						{t("library.choosealocalfolderor")}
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
						<TabsTrigger value="local">
							{t("library.localdirectory")}
						</TabsTrigger>
						<TabsTrigger value="ssh">{t("library.sshdirectory")}</TabsTrigger>
					</TabsList>

					<TabsContent value="local" className="space-y-3 pt-2">
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-local-path`}>
								{t("library.localdirectorypath")}
							</Label>
							<Input
								id={`${id}-local-path`}
								placeholder={t("library.homeuseragentconfigs")}
								value={localPath}
								onChange={(e) => setLocalPath(e.target.value)}
							/>
						</div>
						<p className="text-xs text-muted-foreground">
							{t("library.leaveblanktousethe")}
						</p>
					</TabsContent>

					<TabsContent value="ssh" className="space-y-3 pt-2">
						{sshEnvs.length === 0 ? (
							<p className="text-xs text-muted-foreground">
								{t("library.nosshenvironmentsregisteredyet")}
							</p>
						) : null}
						<div className="space-y-1.5">
							<Label htmlFor={`${id}-ssh-env`}>
								{t("library.sshenvironment")}
							</Label>
							<Select
								disabled={sshEnvs.length === 0}
								value={sshEnvId}
								onValueChange={setSshEnvId}
							>
								<SelectTrigger id={`${id}-ssh-env`} className="w-full">
									<SelectValue
										placeholder={t("library.selectansshenvironment")}
									/>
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
							<Label htmlFor={`${id}-remote-path`}>
								{t("library.remotedirectorypath")}
							</Label>
							<Input
								id={`${id}-remote-path`}
								placeholder={t("library.agentconfigs")}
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
						{t("accounts.common.cancel")}
					</Button>
					<Button disabled={saving} onClick={() => void handleSave()}>
						{saving ? t("shell.saving") : t("library.savesource")}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
