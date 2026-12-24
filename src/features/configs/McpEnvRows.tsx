import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { FieldDescription } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Toggle } from "@/components/ui/toggle";
import { envVar, type Server } from "@/lib/utils/structured";

export function McpEnvRows({
	prefix,
	server,
	codexHttp = false,
	reveal,
	onRevealChange,
	onPatch,
}: {
	prefix: string;
	server: Server;
	codexHttp?: boolean;
	reveal: boolean;
	onRevealChange: (reveal: boolean) => void;
	onPatch: (patch: Partial<Server>) => void;
}) {
	const { t } = useTranslation();
	if (codexHttp) {
		return (
			<FieldDescription className="text-xs">
				{t("configs.codexhttpenvhint")}
			</FieldDescription>
		);
	}
	return (
		<>
			<div className="flex items-center justify-between">
				<span className="text-sm font-medium">{t("configs.environment")}</span>
				<div className="flex gap-2">
					<Toggle
						variant="outline"
						size="sm"
						pressed={reveal}
						onPressedChange={onRevealChange}
					>
						{reveal ? t("configs.hide") : t("configs.reveal")}
					</Toggle>
					<Button
						variant="outline"
						size="sm"
						onClick={() => onPatch({ env: [...server.env, envVar("", "")] })}
					>
						{t("configs.addvariable")}
					</Button>
				</div>
			</div>
			{server.env.map((variable, envIndex) => (
				<div
					// biome-ignore lint/suspicious/noArrayIndexKey: Entries are append-only while editing.
					key={envIndex}
					className="grid gap-2 sm:grid-cols-2"
				>
					<div className="space-y-1.5">
						<Label htmlFor={`${prefix}-key-${envIndex}`}>
							{t("configs.key")}
						</Label>
						<Input
							id={`${prefix}-key-${envIndex}`}
							aria-label={t("configs.environmentkey", {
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
							{t("configs.value")}
						</Label>
						<Input
							id={`${prefix}-val-${envIndex}`}
							aria-label={t("configs.environmentvalue", {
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
						aria-label={t("configs.removeenvironmentvariable", {
							count: envIndex + 1,
						})}
						onClick={() =>
							onPatch({
								env: server.env.filter((_, i) => i !== envIndex),
							})
						}
					>
						{t("configs.removevariable")}
					</Button>
				</div>
			))}
			{server.env.some((variable) => variable.value && !variable.isEnvRef) && (
				<FieldDescription className="text-xs">
					{t("configs.considerenvvarreference", {
						example: `${"$"}VAR`,
					})}
				</FieldDescription>
			)}
		</>
	);
}
