import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { i18n } from "@/lib/i18n";
import { envVar, type Server } from "@/lib/utils/structured";

export function McpEnvRows({
	prefix,
	server,
	reveal,
	onPatch,
}: {
	prefix: string;
	server: Server;
	reveal: boolean;
	onPatch: (patch: Partial<Server>) => void;
}) {
	return (
		<>
			{server.env.map((variable, envIndex) => (
				<div
					// biome-ignore lint/suspicious/noArrayIndexKey: Entries are append-only while editing.
					key={envIndex}
					className="grid gap-2 sm:grid-cols-2"
				>
					<div className="space-y-1.5">
						<Label htmlFor={`${prefix}-key-${envIndex}`}>
							{i18n.t("configs.key")}
						</Label>
						<Input
							id={`${prefix}-key-${envIndex}`}
							aria-label={i18n.t("configs.environmentkey", {
								count: envIndex + 1,
							})}
							value={variable.key}
							onChange={(event) =>
								onPatch({
									env: server.env.map((item, i) =>
										i === envIndex
											? envVar(event.target.value, item.value)
											: item,
									),
								})
							}
						/>
					</div>
					<div className="space-y-1.5">
						<Label htmlFor={`${prefix}-val-${envIndex}`}>
							{i18n.t("configs.value")}
						</Label>
						<Input
							id={`${prefix}-val-${envIndex}`}
							aria-label={i18n.t("configs.environmentvalue", {
								count: envIndex + 1,
							})}
							type={reveal ? "text" : "password"}
							value={variable.value}
							onChange={(event) =>
								onPatch({
									env: server.env.map((item, i) =>
										i === envIndex
											? envVar(item.key, event.target.value)
											: item,
									),
								})
							}
						/>
					</div>
					<Button
						variant="outline"
						size="sm"
						aria-label={i18n.t("configs.removeenvironmentvariable", {
							count: envIndex + 1,
						})}
						onClick={() =>
							onPatch({
								env: server.env.filter((_, i) => i !== envIndex),
							})
						}
					>
						{i18n.t("configs.removevariable")}
					</Button>
				</div>
			))}
		</>
	);
}
