import type { ComponentProps } from "react";
import { useTranslation } from "react-i18next";
import { McpWriteTargets } from "./McpWriteTargets";

export function McpEditorTargets({
	projectScope,
	...props
}: ComponentProps<typeof McpWriteTargets> & { projectScope: boolean }) {
	const { t } = useTranslation();
	if (!projectScope) return <McpWriteTargets {...props} />;
	return (
		<details>
			<summary className="cursor-pointer text-sm text-muted-foreground hover:text-foreground">
				{t("projects.agentoverrides")}
			</summary>
			<div className="mt-3">
				<McpWriteTargets {...props} />
			</div>
		</details>
	);
}
