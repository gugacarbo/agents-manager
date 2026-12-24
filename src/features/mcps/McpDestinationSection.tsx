import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { useReportDirty } from "@/lib/unsaved/use-dirty-guard";
import type { Server } from "@/lib/utils/structured";
import { McpEditorFrame } from "./McpEditorFrame";
import { McpFieldRow } from "./McpFieldRow";
import { McpServerFields } from "./McpServerFields";
import { McpStaleDraft } from "./McpStaleDraft";
import type { McpDestination } from "./mcp-data";
import {
	destinationLabel,
	emptyServer,
	hasErrors,
	isDestinationEditable,
	type ServerFieldErrors,
	scopedDestinationLabel,
	shortPath,
	unorderedSignature,
	validateServer,
} from "./mcp-validation";
import { useFocusFirstError } from "./use-focus-first-error";
import { useRebasedDraft } from "./use-rebased-draft";

interface McpDestinationSectionProps {
	destination: McpDestination;
	destinations: McpDestination[];
	selectedName: string | null;
	baseServer?: Server;
	pending: boolean;
	onSelectDestination: (destinationId: string) => void;
	onSave: (input: {
		destinationId: string;
		label: string;
		server: Server;
		originalName?: string;
	}) => Promise<boolean>;
	onRemove: (
		destinationId: string,
		name: string,
		keep?: boolean,
	) => Promise<boolean>;
	onSavedName: (name: string) => void;
	onDirtyChange: (dirty: boolean) => void;
}

export function McpDestinationSection({
	destination,
	destinations,
	selectedName,
	baseServer,
	pending,
	onSelectDestination,
	onSave,
	onRemove,
	onSavedName,
	onDirtyChange,
}: McpDestinationSectionProps) {
	const { t } = useTranslation();
	const selectId = useId();
	const existing = selectedName
		? destination.servers.find((server) => server.name === selectedName)
		: undefined;
	const { draft, setDraft, stale, reset } = useRebasedDraft(
		existing ?? baseServer ?? emptyServer(),
	);
	const [errors, setErrors] = useState<ServerFieldErrors>({});
	const [confirmOpen, setConfirmOpen] = useState(false);
	const sectionRef = useFocusFirstError(errors);

	const editable = isDestinationEditable(destination);
	const label = destinationLabel(destination, t);
	const originalName = existing?.name;
	const dirty =
		unorderedSignature(draft) !==
		unorderedSignature(existing ?? baseServer ?? emptyServer());
	const removes = Boolean(existing?.enabled) && !draft.enabled;
	useReportDirty(dirty, onDirtyChange);
	const blockedText = destination.error
		? t("mcps.readerror", { message: destination.error })
		: t("mcps.blockeddestination", {
				path: destination.path,
				items: destination.unsupported.join(", "),
			});

	async function handleSave() {
		if (removes && originalName) {
			await onRemove(destination.id, originalName, true);
			return;
		}
		const result = validateServer(
			draft,
			{
				existingNames: destination.servers.map((server) => server.name),
				originalName,
			},
			t,
		);
		setErrors(result.errors);
		if (hasErrors(result.errors)) return;
		const ok = await onSave({
			destinationId: destination.id,
			label,
			server: result.server,
			originalName,
		});
		if (ok) onSavedName(result.server.name);
	}

	async function handleRemove() {
		if (!originalName) return;
		const ok = await onRemove(destination.id, originalName);
		if (ok) setConfirmOpen(false);
	}

	return (
		<McpEditorFrame
			ref={sectionRef}
			label={t("mcps.individualheading")}
			title={selectedName ?? t("mcps.newserver")}
			pending={pending}
			saveLabel={existing ? t("mcps.save") : t("mcps.add")}
			saveDisabled={
				pending || !editable || (existing ? !dirty : !draft.enabled)
			}
			enabled={draft.enabled}
			enabledDisabled={pending || !editable}
			onEnabledChange={(enabled) => setDraft({ ...draft, enabled })}
			onSave={() => void handleSave()}
			onRemove={editable && existing ? () => setConfirmOpen(true) : undefined}
		>
			<div className="border-b border-border px-4 py-3 sm:px-5">
				<McpFieldRow label={t("mcps.destinationlabel")} htmlFor={selectId}>
					<Select value={destination.id} onValueChange={onSelectDestination}>
						<SelectTrigger id={selectId} className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{destinations.map((item) => (
								<SelectItem key={item.id} value={item.id}>
									{scopedDestinationLabel(item, "agent", t)}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
					<div className="flex items-baseline justify-between gap-4 text-xs">
						<code
							title={destination.path}
							className="min-w-0 font-mono text-muted-foreground wrap-anywhere"
						>
							{shortPath(destination.path)}
						</code>
						{editable && (removes || (!existing && draft.enabled)) ? (
							<span className="shrink-0 font-medium">
								{removes ? t("mcps.willremove") : t("mcps.willadd")}
							</span>
						) : null}
					</div>
				</McpFieldRow>
			</div>
			<div className="space-y-3 px-4 py-4 sm:px-5">
				{stale ? <McpStaleDraft onDiscard={reset} /> : null}
				{editable ? (
					<McpServerFields
						value={draft}
						errors={errors}
						disabled={pending}
						codexHttpEnv={destination.agent === "codex" ? "hide" : "none"}
						onChange={setDraft}
					/>
				) : (
					<Alert variant="destructive">
						<AlertTitle>{t("mcps.blockedtitle")}</AlertTitle>
						<AlertDescription>
							<p>{blockedText}</p>
						</AlertDescription>
					</Alert>
				)}
			</div>
			{originalName ? (
				<ConfirmDialog
					open={confirmOpen}
					onOpenChange={setConfirmOpen}
					title={t("mcps.removedestinationtitle", {
						name: originalName,
						destination: label,
					})}
					description={t("mcps.removedestinationdescription", {
						path: destination.path,
					})}
					confirmLabel={t("mcps.remove")}
					cancelLabel={t("mcps.cancel")}
					variant="destructive"
					pending={pending}
					onConfirm={() => void handleRemove()}
				/>
			) : null}
		</McpEditorFrame>
	);
}
