import { KeyRound } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useAiKeyStatus, useSaveAiKey } from "@/lib/hooks/use-ai-key";
import { isTauriRuntime } from "@/lib/ipc/agents";

export function AiModelsSetting() {
	const { t } = useTranslation();
	const [key, setKey] = useState("");
	const status = useAiKeyStatus();
	const save = useSaveAiKey();
	return (
		<section aria-labelledby="ai-models-heading">
			<h2
				id="ai-models-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("aiModels.title")}
			</h2>
			<div className="mt-3 space-y-3 rounded-lg border border-border bg-card p-4">
				<div className="flex items-start gap-3">
					<div className="rounded-md bg-muted p-2 text-muted-foreground">
						<KeyRound className="size-4" aria-hidden="true" />
					</div>
					<div>
						<p className="font-medium text-sm">{t("aiModels.source")}</p>
						<p className="mt-1 text-sm text-muted-foreground">
							{t("aiModels.settingsHint")}
						</p>
					</div>
				</div>
				{!isTauriRuntime() ? (
					<p className="text-sm text-muted-foreground">
						{t("aiModels.desktopOnly")}
					</p>
				) : (
					<>
						<p className="text-sm text-muted-foreground">
							{status.data
								? t("aiModels.configured")
								: t("aiModels.unconfigured")}
						</p>
						<form
							className="flex flex-wrap gap-2"
							onSubmit={(e) => {
								e.preventDefault();
								if (key.trim()) {
									const submittedKey = key;
									setKey("");
									void save.save(submittedKey);
								}
							}}
						>
							<Input
								type="password"
								autoComplete="new-password"
								aria-label={t("aiModels.key")}
								placeholder={t("aiModels.key")}
								className="max-w-sm"
								value={key}
								onChange={(e) => setKey(e.target.value)}
							/>
							<Button type="submit" disabled={!key.trim() || save.isPending}>
								{t("aiModels.saveKey")}
							</Button>
						</form>
						{(save.isError || status.isError) && (
							<p role="alert" className="text-sm text-destructive">
								{t("aiModels.keyError")}
							</p>
						)}
					</>
				)}
			</div>
		</section>
	);
}
