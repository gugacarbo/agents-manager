import type { ReactNode, Ref } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	LoadingState,
	SplitWorkspace,
} from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

interface McpWorkspaceProps {
	loading: boolean;
	error: string;
	onRetry: () => void;
	noAgents: boolean;
	showWorkspace: boolean;
	isWide: boolean;
	editorOpen: boolean;
	detailRef: Ref<HTMLDivElement>;
	catalog: ReactNode;
	detail: ReactNode;
}

export function McpWorkspace({
	loading,
	error,
	onRetry,
	noAgents,
	showWorkspace,
	isWide,
	editorOpen,
	detailRef,
	catalog,
	detail,
}: McpWorkspaceProps) {
	const { t } = useTranslation();
	if (loading) return <LoadingState message={t("mcps.loading")} />;
	if (error) {
		return (
			<ErrorState
				title={t("mcps.loaderror")}
				message={error}
				action={
					<Button variant="outline" onClick={onRetry}>
						{t("mcps.tryagain")}
					</Button>
				}
			/>
		);
	}
	if (!showWorkspace) {
		return (
			<div className="space-y-3">
				<EmptyState
					title={t("mcps.empty")}
					description={t("mcps.emptydescription")}
				/>
				{noAgents ? (
					<Alert>
						<AlertDescription>
							<p>{t("mcps.noinstalledagentshint")}</p>
						</AlertDescription>
					</Alert>
				) : null}
			</div>
		);
	}
	if (isWide) {
		return (
			<SplitWorkspace
				defaultPrimarySize={28}
				minPrimarySize={20}
				maxPrimarySize={45}
				primary={<div className="min-w-0">{catalog}</div>}
				secondary={<div className="min-w-0">{detail}</div>}
			/>
		);
	}
	return (
		<div className="space-y-4">
			<div className="overflow-hidden rounded-xl border border-border bg-card">
				{catalog}
			</div>
			{editorOpen ? (
				<div
					ref={detailRef}
					className="overflow-hidden rounded-xl border border-border bg-card"
				>
					{detail}
				</div>
			) : (
				<EmptyState
					className="border-dashed bg-background"
					title={t("mcps.selectserver")}
					description={t("mcps.selectserverdescription")}
				/>
			)}
		</div>
	);
}
