import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import type { SyncIssueCode } from "@/lib/ipc/claude-accounts";
import type { ActionNotice } from "./use-claude-accounts";

const ISSUE_KEYS = {
	chats: "accounts.claude.notice.issue.chats",
	projects: "accounts.claude.notice.issue.projects",
	archivedIndex: "accounts.claude.notice.issue.archivedIndex",
	sshChats: "accounts.claude.notice.issue.sshChats",
	sshHost: "accounts.claude.notice.issue.sshHost",
	chatCleanup: "accounts.claude.notice.issue.chatCleanup",
	desktopOpen: "accounts.claude.notice.issue.desktopOpen",
} as const satisfies Record<SyncIssueCode, string>;

const TITLE_KEYS = {
	add: "accounts.claude.notice.addTitle",
	switch: "accounts.claude.notice.switchTitle",
	import: "accounts.claude.notice.importTitle",
} as const satisfies Record<ActionNotice["action"], string>;

/** What an action that took effect could not finish. */
export function ClaudeActionNotice({
	notice,
	compact = false,
}: {
	notice: ActionNotice | null;
	/** Edge-to-edge strip for the tray popover. */
	compact?: boolean;
}) {
	const { t } = useTranslation();
	if (!notice) return null;

	// A manual import exists only to sync, so anything left out is an error.
	const failed = notice.action === "import" && notice.syncIssues.length > 0;

	return (
		<Alert
			variant={failed ? "destructive" : "default"}
			className={
				compact
					? "rounded-none border-x-0 border-t-0 px-3 py-1.5 text-xs"
					: undefined
			}
		>
			<AlertTitle className="line-clamp-none">
				{t(TITLE_KEYS[notice.action])}
			</AlertTitle>
			<AlertDescription>
				{notice.relaunchFailed ? (
					<p>{t("accounts.claude.notice.relaunchFailed")}</p>
				) : null}
				{notice.persistFailed ? (
					<p>{t("accounts.claude.notice.persistFailed")}</p>
				) : null}
				{notice.syncIssues.length > 0 ? (
					<ul className="max-h-32 w-full overflow-y-auto break-all">
						{notice.syncIssues.map((issue) => (
							<li key={`${issue.code}:${issue.path}`}>
								{t(ISSUE_KEYS[issue.code], { path: issue.path })}
							</li>
						))}
					</ul>
				) : null}
			</AlertDescription>
		</Alert>
	);
}
