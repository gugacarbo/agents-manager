// cspell:ignore removewithchoice reviewchangesdescription willremove willreplace applychanges
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { shortPath } from "./mcp-validation";

export interface McpChange {
	path: string;
	operation: "remove" | "replace";
}

export function McpChangeReview({
	changes,
	chooseCopy = false,
	pending,
	error,
	onClose,
	onConfirm,
}: {
	changes: McpChange[];
	chooseCopy?: boolean;
	pending: boolean;
	error?: string;
	onClose: () => void;
	onConfirm: (copy: boolean) => void;
}) {
	const { t } = useTranslation();
	return (
		<Dialog
			open
			onOpenChange={(open) => {
				if (!open && !pending) onClose();
			}}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{t("projects.reviewchanges")}</DialogTitle>
					<DialogDescription>
						{t(
							chooseCopy
								? "projects.removewithchoice"
								: "projects.reviewchangesdescription",
						)}
					</DialogDescription>
				</DialogHeader>
				<ul className="divide-y divide-border rounded-lg border border-border">
					{changes.map(({ path, operation }) => (
						<li key={path} className="space-y-1 px-3 py-2 text-sm">
							<span className="font-medium">
								{t(
									operation === "remove"
										? "mcps.willremove"
										: "mcps.willreplace",
								)}
							</span>
							<code className="block font-mono text-xs text-muted-foreground wrap-anywhere">
								{shortPath(path)}
							</code>
						</li>
					))}
				</ul>
				{error && (
					<p role="alert" className="text-sm text-destructive">
						{error}
					</p>
				)}
				<DialogFooter>
					<Button variant="outline" disabled={pending} onClick={onClose}>
						{t("mcps.cancel")}
					</Button>
					{chooseCopy ? (
						<>
							<Button
								variant="destructive"
								disabled={pending}
								onClick={() => onConfirm(false)}
							>
								{t("mcps.remove")}
							</Button>
							<Button disabled={pending} onClick={() => onConfirm(true)}>
								{t("projects.removeandsavelibrary")}
							</Button>
						</>
					) : (
						<Button
							variant={
								changes.every((change) => change.operation === "remove")
									? "destructive"
									: "default"
							}
							disabled={pending}
							onClick={() => onConfirm(false)}
						>
							{t(
								changes.every((change) => change.operation === "remove")
									? "mcps.remove"
									: "projects.applychanges",
							)}
						</Button>
					)}
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
