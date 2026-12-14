import {
	useAppHotkeys,
	useFormatForAria,
	useFormatForDisplay,
	useHotkey,
} from "@tanstack/react-hotkeys";
import { type LucideIcon, RefreshCw, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	CommandDialog,
	CommandEmpty,
	CommandGroup,
	CommandInput,
	CommandItem,
	CommandList,
	CommandSeparator,
} from "@/components/ui/command";
import { Kbd, KbdGroup } from "@/components/ui/kbd";

/** One navigation destination, derived from the shell navigation links. */
export interface CommandPaletteNavItem {
	to: string;
	/** Already-resolved (translated) label, shared with the sidebar link. */
	label: string;
	icon: LucideIcon;
}

interface CommandPaletteProps {
	onNavigate: (path: string) => void;
	/** Navigation entries shown in the palette (same source as the sidebar). */
	navigationItems: readonly CommandPaletteNavItem[];
	onRefreshAgents: () => void;
}

export function CommandPalette({
	onNavigate,
	navigationItems,
	onRefreshAgents,
}: CommandPaletteProps) {
	const { t } = useTranslation();
	const trigger = useRef<HTMLButtonElement>(null);
	const input = useRef<HTMLInputElement>(null);
	const [open, setOpen] = useState(false);

	useEffect(() => {
		if (open) input.current?.focus();
	}, [open]);

	const hotkey = useAppHotkeys()["palette.open"];
	const format = useFormatForDisplay();
	const formatAria = useFormatForAria();
	useHotkey(hotkey, () => setOpen(true));

	return (
		<>
			<Button
				ref={trigger}
				type="button"
				variant="outline"
				size="sm"
				className="w-44 justify-between gap-2 bg-background/60 px-2.5 font-normal text-muted-foreground hover:text-foreground sm:w-56"
				aria-haspopup="dialog"
				aria-keyshortcuts={
					hotkey?.hotkey ? formatAria(hotkey.hotkey) : undefined
				}
				onClick={() => {
					trigger.current?.focus();
					setOpen(true);
				}}
			>
				<span className="flex items-center gap-2">
					<Search className="size-3.5" aria-hidden="true" />
					<span>{t("ui.search")}</span>
				</span>
				{hotkey?.hotkey ? (
					<KbdGroup>
						<Kbd>{format(hotkey.hotkey)}</Kbd>
					</KbdGroup>
				) : null}
			</Button>
			<CommandDialog
				open={open}
				onOpenChange={setOpen}
				title={t("ui.commandpalette")}
			>
				<CommandInput
					ref={input}
					aria-label={t("ui.searchcommands")}
					placeholder={t("ui.searchcommands2")}
					onClose={() => setOpen(false)}
				/>
				<CommandList>
					<CommandEmpty>{t("ui.nocommandsfound")}</CommandEmpty>
					<CommandGroup heading={t("ui.navigation")}>
						{navigationItems.map(({ to, label, icon: Icon }) => (
							<CommandItem
								key={to}
								onSelect={() => {
									setOpen(false);
									onNavigate(to);
								}}
							>
								<Icon className="size-4" aria-hidden="true" />
								{label}
							</CommandItem>
						))}
					</CommandGroup>
					<CommandSeparator />
					<CommandGroup heading={t("ui.actions")}>
						<CommandItem
							onSelect={() => {
								setOpen(false);
								onRefreshAgents();
							}}
						>
							<RefreshCw className="size-4" aria-hidden="true" />
							{t("ui.refreshagents")}
						</CommandItem>
					</CommandGroup>
				</CommandList>
			</CommandDialog>
		</>
	);
}
