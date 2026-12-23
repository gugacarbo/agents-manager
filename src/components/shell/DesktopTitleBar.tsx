import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import {
	type ReactNode,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { BrandMark } from "@/components/shell/BrandMark";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { i18n } from "@/lib/i18n";

interface DesktopTitleBarProps {
	leading?: ReactNode;
	breadcrumb?: ReactNode;
	actions?: ReactNode;
	offsetSidebar?: boolean;
}

interface WindowFrameState {
	maximized: boolean;
	fullscreen: boolean;
}

export function DesktopTitleBar({
	leading,
	breadcrumb,
	actions,
	offsetSidebar = false,
}: DesktopTitleBarProps) {
	const { t } = useTranslation();
	const [frameState, setFrameState] = useState<WindowFrameState>({
		maximized: false,
		fullscreen: false,
	});
	const revisionRef = useRef(0);

	const syncWindowState = useCallback(async () => {
		const current = ++revisionRef.current;
		try {
			const appWindow = getCurrentWindow();
			const [maximized, fullscreen] = await Promise.all([
				appWindow.isMaximized(),
				appWindow.isFullscreen(),
			]);
			if (current === revisionRef.current) {
				setFrameState({
					maximized: maximized === true,
					fullscreen: fullscreen === true,
				});
			}
		} catch {
			if (current === revisionRef.current) {
				setFrameState({ maximized: false, fullscreen: false });
			}
		}
	}, []);

	useEffect(() => {
		const update = () => {
			void syncWindowState();
		};
		window.addEventListener("resize", update);
		window.addEventListener("focus", update);
		update();

		return () => {
			++revisionRef.current;
			window.removeEventListener("resize", update);
			window.removeEventListener("focus", update);
		};
	}, [syncWindowState]);

	const isExpanded = frameState.maximized || frameState.fullscreen;
	const expandLabel = isExpanded
		? t("shell.restorewindow")
		: t("shell.maximizewindow");

	const handleWindowControl = async (
		action: "minimize" | "expand" | "close",
	) => {
		try {
			const appWindow = getCurrentWindow();
			if (action === "minimize") {
				await appWindow.minimize();
			} else if (action === "close") {
				await appWindow.close();
			} else if (frameState.fullscreen) {
				await appWindow.setFullscreen(false);
				await syncWindowState();
			} else {
				await appWindow.toggleMaximize();
				await syncWindowState();
			}
		} catch {
			toast.error(i18n.t("shell.couldnotupdatethewindow"));
		}
	};

	return (
		<header
			data-testid="desktop-title-bar"
			className="workspace-toolbar-grid relative z-20 grid min-h-(--title-bar-height) shrink-0 select-none items-center overscroll-contain border-b border-border bg-sidebar py-1.5 text-foreground"
		>
			<div className="flex min-w-0 items-center overflow-hidden">
				{leading ? (
					<div className="flex shrink-0 items-center gap-1.5 pl-2">
						{leading}
						{breadcrumb ? (
							<Separator orientation="vertical" className="h-4" />
						) : null}
					</div>
				) : null}
				<div
					data-tauri-drag-region
					className="flex h-full min-w-0 flex-1 items-center gap-2 px-3"
				>
					{breadcrumb ? (
						// Only the links take the pointer: everywhere else still drags.
						<div className="pointer-events-none flex min-w-0 items-center gap-1.5 truncate text-xs text-muted-foreground [&_a]:pointer-events-auto">
							{breadcrumb}
						</div>
					) : (
						<>
							<BrandMark
								variant="glyph"
								className={
									offsetSidebar
										? "pointer-events-none size-4 shrink-0 text-primary md:hidden"
										: "pointer-events-none size-4 shrink-0 text-primary"
								}
							/>
							<span
								className={
									offsetSidebar
										? "pointer-events-none truncate text-xs font-semibold md:hidden"
										: "pointer-events-none truncate text-xs font-semibold"
								}
							>
								{t("app.name")}
							</span>
						</>
					)}
				</div>
			</div>
			{actions ? (
				<div className="flex items-center px-2">{actions}</div>
			) : (
				<div />
			)}
			<fieldset className="col-start-3 col-end-5 flex min-w-0 justify-end gap-1 px-2">
				<legend className="sr-only">{t("shell.windowcontrols")}</legend>
				<Button
					variant="ghost"
					size="icon-sm"
					aria-label={t("shell.minimizewindow")}
					title={t("shell.minimizewindow")}
					onClick={() => {
						void handleWindowControl("minimize");
					}}
				>
					<Minus className="size-3.5" aria-hidden="true" />
				</Button>
				<Button
					variant="ghost"
					size="icon-sm"
					aria-label={expandLabel}
					title={expandLabel}
					onClick={() => {
						void handleWindowControl("expand");
					}}
				>
					{isExpanded ? (
						<Copy className="size-3.5 -scale-x-100" aria-hidden="true" />
					) : (
						<Square className="size-3.5" aria-hidden="true" />
					)}
				</Button>
				<Button
					variant="ghost"
					size="icon-sm"
					className="hover:bg-destructive hover:text-destructive-foreground"
					aria-label={t("shell.closewindow")}
					title={t("shell.closewindow")}
					onClick={() => {
						void handleWindowControl("close");
					}}
				>
					<X className="size-3.5" aria-hidden="true" />
				</Button>
			</fieldset>
		</header>
	);
}
