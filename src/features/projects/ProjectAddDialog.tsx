import { FolderOpen } from "lucide-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { ErrorState } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogClose,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { projects } from "@/lib/ipc/projects";

interface ProjectAddDialogProps {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	path: string;
	onPathChange: (path: string) => void;
	onSubmit: (event: React.FormEvent) => void;
	pending: boolean;
	error: string;
}

export function ProjectAddDialog({
	open,
	onOpenChange,
	path,
	onPathChange,
	onSubmit,
	pending,
	error,
}: ProjectAddDialogProps) {
	const { t } = useTranslation();
	const inputId = useId();
	const [pickerError, setPickerError] = useState("");
	const [picking, setPicking] = useState(false);
	async function pickFolder() {
		setPickerError("");
		setPicking(true);
		try {
			const folder = await projects.pickFolder();
			if (folder) onPathChange(folder);
		} catch (err) {
			setPickerError(projects.message(err));
		} finally {
			setPicking(false);
		}
	}
	return (
		<Dialog open={open} onOpenChange={onOpenChange}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{t("projects.addproject")}</DialogTitle>
					<DialogDescription>
						{t("projects.addfolderdescription")}
					</DialogDescription>
				</DialogHeader>
				<form onSubmit={onSubmit} className="space-y-4">
					<Field>
						<FieldLabel htmlFor={inputId}>
							{t("projects.projectfolderpath")}
						</FieldLabel>
						<div className="flex gap-2">
							<Input
								id={inputId}
								className="font-mono text-xs"
								value={path}
								onChange={(event) => onPathChange(event.target.value)}
								placeholder={t("projects.homeuserproject")}
								disabled={pending}
								required
							/>
							<Button
								type="button"
								variant="outline"
								disabled={pending || picking}
								onClick={() => void pickFolder()}
							>
								<FolderOpen aria-hidden="true" />
								{t("projects.browsefolder")}
							</Button>
						</div>
					</Field>
					{(error || pickerError) && (
						<ErrorState
							title={t("projects.couldnotcompleteprojectoperation")}
							message={error || pickerError}
						/>
					)}
					<DialogFooter>
						<DialogClose asChild>
							<Button variant="outline" disabled={pending}>
								{t("accounts.common.cancel")}
							</Button>
						</DialogClose>
						<Button type="submit" disabled={pending || !path.trim()}>
							{t("projects.addproject")}
						</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
