import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { useReportDirty } from "@/lib/unsaved/use-dirty-guard";
import type { Server } from "@/lib/utils/structured";
import { McpEditorFrame } from "./McpEditorFrame";
import { McpEditorTargets } from "./McpEditorTargets";
import { McpServerFields } from "./McpServerFields";
import { McpStaleDraft } from "./McpStaleDraft";
import type { McpDestination } from "./mcp-data";
import {
	changesFile,
	codexHttpEnvMode,
	emptyServer,
	hasErrors,
	initialEnabled,
	isDestinationEditable,
	type ServerFieldErrors,
	sameDefinition,
	unorderedSignature,
	validateServer,
	writeStatus,
} from "./mcp-validation";
import { useFocusFirstError } from "./use-focus-first-error";
import { useRebasedDraft, useRebasedFlags } from "./use-rebased-draft";

interface McpGlobalSectionProps {
	server?: Server;
	names: string[];
	destinations: McpDestination[];
	pending: boolean;
	onSave: (input: {
		server: Server;
		enabledIn: Record<string, boolean>;
		originalName?: string;
	}) => Promise<boolean>;
	onRemove?: (name: string) => Promise<boolean>;
	projectScope?: boolean;
	onSavedName: (name: string) => void;
	onDirtyChange: (dirty: boolean) => void;
}

function definitionSignature(server: Server) {
	return unorderedSignature({ ...server, enabled: true });
}

export function McpGlobalSection({
	server,
	names,
	destinations,
	pending,
	onSave,
	onRemove,
	projectScope = false,
	onSavedName,
	onDirtyChange,
}: McpGlobalSectionProps) {
	const { t } = useTranslation();
	// The on/off state is per destination here (`enabledIn`), not in the draft.
	const { draft, setDraft, stale, reset } = useRebasedDraft(
		server ?? emptyServer(),
		definitionSignature,
	);
	const savedEnabled = initialEnabled(destinations, server?.name);
	const [enabledIn, setEnabledIn] = useRebasedFlags(savedEnabled);
	const [errors, setErrors] = useState<ServerFieldErrors>({});
	const [confirmOpen, setConfirmOpen] = useState(false);
	const sectionRef = useFocusFirstError(errors);

	const originalName = server?.name;
	useReportDirty(
		!sameDefinition(draft, server ?? emptyServer()) ||
			destinations.some(({ id }) => enabledIn[id] !== savedEnabled[id]),
		onDirtyChange,
	);
	const blocked = destinations.filter(
		(destination) => !isDestinationEditable(destination),
	);
	const diverges = Boolean(
		server &&
			destinations.some((destination) =>
				destination.servers.some(
					(item) => item.name === server.name && !sameDefinition(item, server),
				),
			),
	);
	const sourceAgent = destinations.find((destination) =>
		destination.servers.some((item) => item.name === originalName),
	)?.agentName;
	const unavailable = blocked.length > 0 || destinations.length === 0;
	const fieldsDisabled = pending || unavailable;
	const targets = destinations.map((destination) => {
		const enabled = enabledIn[destination.id] ?? false;
		return {
			destination,
			enabled,
			status: writeStatus(
				destination,
				{ ...draft, enabled },
				originalName,
				projectScope,
			),
		};
	});
	// Off everywhere, only the app's library holds the definition to edit.
	const onlyInLibrary = targets.every(({ status }) => status === "absent");
	const hasChanges =
		targets.some(({ status }) => changesFile(status)) ||
		(onlyInLibrary && (!server || !sameDefinition(server, draft)));
	function setAllEnabled(enabled: boolean) {
		const holders = destinations.filter(({ servers }) =>
			servers.some((item) => item.name === originalName),
		);
		setEnabledIn((current) =>
			Object.fromEntries(
				destinations.map((destination) => {
					const reachable =
						projectScope ||
						!enabled ||
						holders.length === 0 ||
						holders.includes(destination);
					return [
						destination.id,
						reachable ? enabled : (current[destination.id] ?? false),
					];
				}),
			),
		);
	}

	async function handleSave() {
		const result = validateServer(
			draft,
			{ existingNames: names, originalName },
			t,
		);
		setErrors(result.errors);
		if (hasErrors(result.errors)) return;
		const ok = await onSave({
			server: result.server,
			enabledIn,
			originalName,
		});
		if (ok) onSavedName(result.server.name);
	}

	async function handleRemove() {
		if (!originalName || !onRemove) return;
		const ok = await onRemove(originalName);
		if (ok) setConfirmOpen(false);
	}

	return (
		<McpEditorFrame
			ref={sectionRef}
			label={projectScope ? t("projects.sharedmcp") : t("mcps.globalheading")}
			title={originalName ?? t("mcps.newserver")}
			pending={pending}
			saveLabel={t("mcps.save")}
			saveDisabled={fieldsDisabled || !hasChanges}
			enabled={
				projectScope
					? targets.length > 0 && targets.every((target) => target.enabled)
					: targets.some((target) => target.enabled)
			}
			enabledLabel={projectScope ? t("projects.allagents") : undefined}
			enabledDisabled={fieldsDisabled}
			onEnabledChange={setAllEnabled}
			onSave={() => void handleSave()}
			onRemove={
				originalName && onRemove ? () => setConfirmOpen(true) : undefined
			}
		>
			<div className="space-y-3 border-b border-border px-4 py-3 empty:hidden sm:px-5">
				{!projectScope && (
					<McpEditorTargets
						projectScope={projectScope}
						targets={targets}
						disabled={fieldsDisabled}
						onEnabledChange={(id, enabled) =>
							setEnabledIn((current) => ({ ...current, [id]: enabled }))
						}
					/>
				)}
				{stale ? <McpStaleDraft onDiscard={reset} /> : null}
				{diverges && !unavailable ? (
					<p className="text-xs text-muted-foreground">
						{t("mcps.divergentwarning", { agent: sourceAgent })}
					</p>
				) : null}
				{blocked.length > 0 ? (
					<Alert variant="destructive">
						<AlertTitle>{t("mcps.blockedtitle")}</AlertTitle>
						<AlertDescription>
							<p>
								{t("mcps.errorblocked", {
									items: blocked
										.map((destination) => destination.path)
										.join(", "),
								})}
							</p>
						</AlertDescription>
					</Alert>
				) : null}
				{destinations.length === 0 ? (
					<Alert>
						<AlertTitle>{t("mcps.errornosagents")}</AlertTitle>
						<AlertDescription>
							<p>{t("mcps.noinstalledagentshint")}</p>
						</AlertDescription>
					</Alert>
				) : null}
			</div>
			<div className="px-4 py-4 sm:px-5">
				<McpServerFields
					value={draft}
					errors={errors}
					disabled={fieldsDisabled}
					codexHttpEnv={codexHttpEnvMode(targets)}
					onChange={setDraft}
				/>
			</div>
			{originalName && onRemove ? (
				<ConfirmDialog
					open={confirmOpen}
					onOpenChange={setConfirmOpen}
					title={
						projectScope
							? t("projects.removeprojectmcp", { name: originalName })
							: t("mcps.removeglobaltitle", { name: originalName })
					}
					description={
						projectScope
							? t("projects.removeprojectmcpdescription")
							: t("mcps.removeglobaldescription")
					}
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
