import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty";
import { Spinner } from "@/components/ui/spinner";
import type { RemoteEntry } from "@/lib/ipc/remote-configs";
export function RemoteFileList({
	entries,
	listing,
	busy,
	onOpen,
}: {
	entries: RemoteEntry[];
	listing: boolean;
	busy: boolean;
	onOpen: (entry: RemoteEntry) => void;
}) {
	const { t } = useTranslation();
	return (
		<>
			<h2 className="font-semibold">
				{t("configs.remoteglobalconfigurations")}
			</h2>
			{entries.length ? (
				<div className="flex flex-wrap gap-2">
					{entries.map((entry) => (
						<Button
							variant="outline"
							key={entry.id}
							disabled={busy}
							onClick={() => onOpen(entry)}
						>
							{entry.label}
						</Button>
					))}
				</div>
			) : listing ? (
				<p
					role="status"
					className="flex items-center gap-2 text-sm text-muted-foreground"
				>
					<Spinner aria-hidden="true" />
					<span>{t("configs.loadingremotefiles")}</span>
				</p>
			) : (
				<Empty className="items-start border-none p-0 text-left md:p-0">
					<EmptyHeader className="items-start text-left">
						<EmptyDescription>
							{t("configs.nosupportedfilesfound")}
						</EmptyDescription>
					</EmptyHeader>
				</Empty>
			)}
		</>
	);
}
