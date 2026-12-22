import { type ReactNode, type Ref, useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";

interface McpEditorFrameProps {
	ref?: Ref<HTMLElement>;
	label: string;
	title: string;
	pending: boolean;
	saveLabel: string;
	saveDisabled: boolean;
	enabled: boolean;
	enabledLabel?: string;
	enabledDisabled: boolean;
	onEnabledChange: (enabled: boolean) => void;
	onSave: () => void;
	onRemove?: () => void;
	children: ReactNode;
}

/** Editor shell: server name and its actions on top, content below. */
export function McpEditorFrame({
	ref,
	label,
	title,
	pending,
	saveLabel,
	saveDisabled,
	enabled,
	enabledLabel,
	enabledDisabled,
	onEnabledChange,
	onSave,
	onRemove,
	children,
}: McpEditorFrameProps) {
	const { t } = useTranslation();
	const enabledId = useId();
	return (
		<section ref={ref} aria-label={label}>
			<header className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-b border-border px-4 py-3 sm:px-5">
				<h2 className="min-w-0 text-base font-semibold wrap-anywhere">
					{title}
				</h2>
				<div className="flex items-center gap-2">
					<FieldLabel
						htmlFor={enabledId}
						className="font-normal text-muted-foreground"
					>
						{enabledLabel ?? t("configs.enabled")}
					</FieldLabel>
					<Switch
						id={enabledId}
						className="mr-2"
						checked={enabled}
						disabled={enabledDisabled}
						onCheckedChange={onEnabledChange}
					/>
					{onRemove ? (
						<Button
							variant="ghost"
							className="text-destructive hover:text-destructive"
							disabled={pending}
							onClick={onRemove}
						>
							{t("mcps.remove")}
						</Button>
					) : null}
					<Button variant="outline" disabled={saveDisabled} onClick={onSave}>
						{pending ? t("mcps.saving") : saveLabel}
					</Button>
				</div>
			</header>
			{children}
		</section>
	);
}
