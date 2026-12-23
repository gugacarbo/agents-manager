import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { DiffViewer } from "@/components/widgets/CodeEditor";

export type PreviousVersionsDialogProps = {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	versions: { id: string; createdAt: string }[] | undefined;
	selected: string | null;
	onSelect: (id: string) => void;
	/** Already masked unless the editor is revealing secrets. */
	diff: { current: string; previous: string } | null;
	language: "json" | "toml" | "markdown";
	confirming: boolean;
	busy: boolean;
	error: string;
	onRestore: () => void;
};

export function PreviousVersionsDialog({
	open,
	onOpenChange,
	versions,
	selected,
	onSelect,
	diff,
	language,
	confirming,
	busy,
	error,
	onRestore,
}: PreviousVersionsDialogProps) {
	const { t, i18n } = useTranslation();
	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent className="max-h-screen overflow-y-auto sm:max-w-3xl">
				<DialogHeader>
					<DialogTitle>{t("configs.previousversions")}</DialogTitle>
					<DialogDescription>
						{t("configs.previousversionsdescription")}
					</DialogDescription>
				</DialogHeader>
				{error && (
					<Alert variant="destructive">
						<AlertDescription>{error}</AlertDescription>
					</Alert>
				)}
				{versions?.length === 0 && (
					<p className="text-sm text-muted-foreground">
						{t("configs.nopreviousversions")}
					</p>
				)}
				<ul className="flex max-h-40 flex-col gap-1 overflow-y-auto">
					{versions?.map((version) => (
						<li key={version.id}>
							<Button
								variant={selected === version.id ? "secondary" : "ghost"}
								aria-pressed={selected === version.id}
								disabled={busy}
								onClick={() => onSelect(version.id)}
							>
								{new Date(version.createdAt).toLocaleString(i18n.language)}
							</Button>
						</li>
					))}
				</ul>
				{diff && (
					<DiffViewer
						original={diff.current}
						modified={diff.previous}
						language={language}
						className="demo-editor-height"
					/>
				)}
				{confirming && <p role="status">{t("configs.confirmrestorehint")}</p>}
				<DialogFooter>
					<Button disabled={!diff || busy} onClick={onRestore}>
						{confirming
							? t("configs.confirmrestore")
							: t("configs.restoreversion")}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
