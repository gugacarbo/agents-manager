import { type CustomHotkeys, HotkeysProvider } from "@tanstack/react-hotkeys";
import { RouterProvider } from "@tanstack/react-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { lazy, Suspense, useEffect, useMemo } from "react";
import { ErrorBoundary } from "@/components/shell/ErrorBoundary";
import { TrayFallback } from "@/components/shell/TrayFallback";
import { useClaudeSwitcherSync } from "@/features/claude-accounts";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { appHotkeys } from "@/lib/utils/app-hotkeys";
import { createAppRouter } from "./router";

// The tray popover is a separate window; keep its code out of the main bundle.
const TrayMenuView = lazy(() =>
	import("@/features/claude-accounts/TrayMenuView").then((module) => ({
		default: module.TrayMenuView,
	})),
);

function useDesktopWindowCorners() {
	useEffect(() => {
		if (!isTauriRuntime()) return;

		const root = document.documentElement;
		const roundedClass = "desktop-window-rounded";
		const shellClass = "desktop-app-shell";
		root.classList.add(shellClass);
		let revision = 0;

		const syncCorners = async () => {
			const current = ++revision;
			try {
				const appWindow = getCurrentWindow();
				const [maximized, fullscreen] = await Promise.all([
					appWindow.isMaximized(),
					appWindow.isFullscreen(),
				]);
				if (current === revision) {
					root.classList.toggle(
						roundedClass,
						maximized === false && fullscreen === false,
					);
				}
			} catch {
				if (current === revision) root.classList.remove(roundedClass);
			}
		};

		const update = () => {
			void syncCorners();
		};
		window.addEventListener("resize", update);
		window.addEventListener("focus", update);
		update();

		return () => {
			++revision;
			window.removeEventListener("resize", update);
			window.removeEventListener("focus", update);
			root.classList.remove(roundedClass);
			root.classList.remove(shellClass);
		};
	}, []);
}

function AppContent() {
	useDesktopWindowCorners();
	useClaudeSwitcherSync();
	const isTrayMenu =
		typeof window !== "undefined" &&
		window.location.hash.startsWith("#/tray-menu");
	const router = useMemo(() => createAppRouter(), []);
	if (isTrayMenu) {
		return (
			<ErrorBoundary fallback={(reset) => <TrayFallback onRetry={reset} />}>
				<Suspense fallback={null}>
					<TrayMenuView />
				</Suspense>
			</ErrorBoundary>
		);
	}
	return <RouterProvider router={router} />;
}

export function App() {
	let customHotkeys: CustomHotkeys<typeof appHotkeys> = {};
	try {
		customHotkeys = JSON.parse(localStorage.getItem("app-hotkeys") ?? "{}");
	} catch {
		/* Ignore invalid saved settings. */
	}
	return (
		<HotkeysProvider
			appHotkeys={appHotkeys}
			customHotkeys={customHotkeys}
			onCustomHotkeysChange={(value) => {
				try {
					localStorage.setItem("app-hotkeys", JSON.stringify(value));
				} catch {
					/* Storage may be unavailable. */
				}
			}}
		>
			<AppContent />
		</HotkeysProvider>
	);
}
