import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { PreviousVersions as VersionsButton } from "@/components/widgets/PreviousVersions";
import { type ConfigDocument, configs } from "@/lib/ipc/configs";
import { configBackups } from "@/lib/ipc/configs-backups";
import { invalidateAgentFiles } from "./invalidate-agent-state";

export function PreviousVersions({
	base,
	reveal,
	disabled,
	onRestored,
}: {
	base: ConfigDocument;
	reveal: boolean;
	disabled: boolean;
	onRestored: () => Promise<void>;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const { path, format } = base.entry;
	return (
		<VersionsButton
			queryKey={["config-backups", path]}
			list={() => configBackups.list(path)}
			read={(id) => configBackups.read(path, id)}
			restore={(id) => configBackups.restore(path, id, base.sha256)}
			current={base}
			language={format}
			reveal={reveal}
			disabled={disabled}
			onRestored={async () => {
				await onRestored();
				toast.success(t("configs.versionrestored"));
			}}
			onSettled={() => void invalidateAgentFiles(queryClient)}
			errorMessage={configs.message}
		/>
	);
}
