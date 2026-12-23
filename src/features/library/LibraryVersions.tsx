import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import type { LibraryItemContent } from "@/bindings/tauri";
import { PreviousVersions } from "@/components/widgets/PreviousVersions";
import {
	type LibraryItem,
	library,
	libraryImportCandidatesQueryKey,
	libraryItemContentQueryKey,
	libraryItemsQueryKey,
} from "@/lib/ipc/library";

export function LibraryVersions({
	item,
	current,
}: {
	item: LibraryItem;
	current: LibraryItemContent;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	return (
		<PreviousVersions
			queryKey={["library-versions", item.id]}
			list={() => library.versions(item.id)}
			read={(id) => library.readVersion(item.id, id)}
			restore={(id) => library.restoreVersion(item.id, id, current.content)}
			current={current}
			language={
				item.category === "mcps" || item.category === "settings"
					? "json"
					: "markdown"
			}
			onRestored={async () => {
				toast.success(t("configs.versionrestored"));
			}}
			onSettled={() => {
				for (const queryKey of [
					libraryItemContentQueryKey(item.id),
					libraryItemsQueryKey,
					libraryImportCandidatesQueryKey,
				]) {
					void queryClient.invalidateQueries({ queryKey });
				}
			}}
			errorMessage={library.message}
		/>
	);
}
