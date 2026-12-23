import { useState } from "react";
import { useTranslation } from "react-i18next";
import { ConfirmDialog } from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { FieldSet } from "@/components/ui/field";
import {
	parseStructured,
	removedNestedKeys,
	type Server,
} from "@/lib/utils/structured";
import { McpForm } from "./McpForm";
import { SettingsForm } from "./SettingsForm";
export type StructuredPatch = {
	mcpServers?: Server[];
	settingsPatch?: Record<string, unknown>;
	settingsRemove?: string[];
};
export function StructuredEditor({
	content,
	format,
	agent,
	category,
	busy,
	reveal,
	onRevealChange,
	onPreview,
	onChange,
}: {
	content: string;
	format: "json" | "toml";
	agent?: string;
	category: "mcps" | "settings";
	busy: boolean;
	/** Shared with the editor's main reveal toggle so the structured
	 * forms and the raw editor always agree on masking. */
	reveal?: boolean;
	onRevealChange?: (reveal: boolean) => void;
	onPreview: (patch: StructuredPatch, toRaw: boolean) => Promise<void>;
	onChange: () => void;
}) {
	const { t } = useTranslation();
	const [initial] = useState(() => parseStructured(content, format, agent));
	const [servers, setServers] = useState(initial.servers);
	const [settings, setSettings] = useState(() =>
		Object.fromEntries(
			Object.entries(initial.settings).map(([key, value]) => [
				key,
				JSON.stringify(value),
			]),
		),
	);
	const [error, setError] = useState("");
	const [changed, setChanged] = useState(false);
	const [discardOpen, setDiscardOpen] = useState(false);
	const unsupported = initial.unsupported;
	async function preview(toRaw: boolean) {
		try {
			// Switching to Raw must never be blocked by unsupported values:
			// Raw is exactly where those values stay intact and editable.
			if (!toRaw && unsupported.length > 0) {
				throw new Error(
					t("configs.structuredunsupported", {
						items: unsupported.join(", "),
					}),
				);
			}
			// Nothing to carry over: Raw keeps the untouched source.
			if (toRaw && (!changed || unsupported.length > 0)) {
				setError("");
				await onPreview({}, true);
				return;
			}
			const patch: StructuredPatch = {};
			if (category === "mcps") {
				if (
					servers.some((server) => !server.name.trim()) ||
					new Set(servers.map((server) => server.name)).size !== servers.length
				)
					throw new Error(t("configs.servernamesunique"));
				for (const server of servers) {
					if (server.transport === "stdio" && !(server.command ?? "").trim()) {
						throw new Error(
							t("configs.servercommandrequired", { name: server.name }),
						);
					}
					if (server.transport === "http" && !(server.url ?? "").trim()) {
						throw new Error(
							t("configs.serverurlrequired", { name: server.name }),
						);
					}
					if ((server.args ?? []).some((arg) => arg === "")) {
						throw new Error(
							t("configs.serverargsempty", { name: server.name }),
						);
					}
					const envKeys = server.env.map((variable) => variable.key);
					if (envKeys.some((key) => !key.trim())) {
						throw new Error(
							t("configs.serverenvkeyempty", { name: server.name }),
						);
					}
					if (new Set(envKeys).size !== envKeys.length) {
						throw new Error(
							t("configs.serverenvkeyunique", { name: server.name }),
						);
					}
				}
				// Complete list: the backend treats it as the truth, so removed
				// or renamed servers disappear from disk instead of lingering.
				patch.mcpServers = servers;
			} else {
				const entries: Array<[string, unknown]> = Object.entries(settings)
					.filter(
						([key, value]) => value !== JSON.stringify(initial.settings[key]),
					)
					.map(([key, value]) => [key, JSON.parse(value)] as [string, unknown]);
				// Removed settings go explicitly in `settingsRemove`; a literal
				// `null` typed by the user is a JSON value, not a deletion.
				const removed = Object.keys(initial.settings).filter(
					(key) => !(key in settings),
				);
				const nested = entries.flatMap(([key, value]) =>
					removedNestedKeys(initial.settings[key], value, key),
				);
				if (nested.length > 0) {
					throw new Error(
						t("configs.nestedremovalunsupported", {
							items: nested.join(", "),
						}),
					);
				}
				patch.settingsPatch = Object.fromEntries(entries);
				if (removed.length > 0) patch.settingsRemove = removed;
			}
			setError("");
			await onPreview(patch, toRaw);
		} catch (err) {
			setError(err instanceof Error ? err.message : String(err));
			// The form cannot be carried over: leaving it must be explicit.
			if (toRaw) setDiscardOpen(true);
		}
	}
	return (
		<Card className="rounded-lg">
			<CardContent className="space-y-4 p-4">
				{unsupported.length > 0 && (
					<Alert variant="destructive">
						<AlertDescription>
							{t("configs.structuredunsupportedalert", {
								items: unsupported.join(", "),
							})}
						</AlertDescription>
					</Alert>
				)}
				<FieldSet disabled={busy || unsupported.length > 0}>
					{category === "mcps" ? (
						<McpForm
							servers={servers}
							agent={agent}
							reveal={reveal}
							onRevealChange={onRevealChange}
							onChange={(value) => {
								setServers(value);
								setChanged(true);
								onChange();
							}}
						/>
					) : (
						<SettingsForm
							settings={settings}
							reveal={reveal}
							onRevealChange={onRevealChange}
							onChange={(value) => {
								setSettings(value);
								setChanged(true);
								onChange();
							}}
						/>
					)}
				</FieldSet>
				{error && (
					<Alert variant="destructive">
						<AlertDescription>{error}</AlertDescription>
					</Alert>
				)}
				{format === "json" && (
					<p className="text-xs text-muted-foreground">
						{t("configs.structuredjsonnote")}
					</p>
				)}
				<ConfirmDialog
					open={discardOpen}
					onOpenChange={setDiscardOpen}
					title={t("mcps.discardtitle")}
					description={t("patterns.unsaveddescription")}
					confirmLabel={t("mcps.discard")}
					cancelLabel={t("mcps.cancel")}
					variant="destructive"
					onConfirm={() => void onPreview({}, true)}
				/>
				<div className="flex flex-wrap gap-2">
					<Button
						variant="outline"
						disabled={busy || unsupported.length > 0}
						onClick={() => void preview(false)}
					>
						{t("configs.previewchanges")}
					</Button>
					<Button
						variant="outline"
						disabled={busy}
						onClick={() => void preview(true)}
					>
						{t("configs.switchtoraw")}
					</Button>
				</div>
			</CardContent>
		</Card>
	);
}
