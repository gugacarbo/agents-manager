import { useHotkey } from "@tanstack/react-hotkeys";
import { type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import {
	hideTrayMenu,
	listenTrayPointerLeave,
	resizeTrayMenu,
} from "@/lib/tray";
import { computeDesiredTrayHeight } from "./tray-menu-utils";

/** Syncs tray popover clock, outside-click/Escape dismissal, pointer leave reset, and dynamic content height. */
export function useTrayWindowLifecycle({
	containerRef,
	mainRef,
	mainContentRef,
	hasPendingConfirmation,
	onDismissConfirmation,
	onPointerLeaveMenu,
	onRefreshClock,
}: {
	containerRef: RefObject<HTMLDivElement | null>;
	mainRef: RefObject<HTMLElement | null>;
	mainContentRef: RefObject<HTMLDivElement | null>;
	hasPendingConfirmation: boolean;
	onDismissConfirmation: () => void;
	onPointerLeaveMenu: () => void;
	onRefreshClock: () => void;
}) {
	const lastSentHeightRef = useRef<number | null>(null);
	useHotkey(
		"Escape",
		() => {
			if (hasPendingConfirmation) onDismissConfirmation();
			else {
				onPointerLeaveMenu();
				void hideTrayMenu();
			}
		},
		{ ignoreInputs: false, target: window },
	);

	useEffect(() => {
		let disposed = false;
		let unlistenPointerLeave: (() => void) | null = null;
		void listenTrayPointerLeave(() => {
			if (!disposed) {
				onPointerLeaveMenu();
			}
		}).then((unlisten) => {
			if (disposed) {
				unlisten();
			} else {
				unlistenPointerLeave = unlisten;
			}
		});

		const handleBlur = () => {
			onPointerLeaveMenu();
			onDismissConfirmation();
			if (document.visibilityState === "visible") {
				void hideTrayMenu();
			}
		};
		const handleVisibility = () => {
			if (document.visibilityState === "visible") {
				onRefreshClock();
			} else {
				onPointerLeaveMenu();
				onDismissConfirmation();
			}
		};
		const handleRootLeave = () => {
			onPointerLeaveMenu();
		};
		const handleWindowOut = (event: MouseEvent) => {
			if (event.relatedTarget === null) {
				onPointerLeaveMenu();
			}
		};

		const root = document.documentElement;
		const intervalId = window.setInterval(onRefreshClock, 30_000);
		window.addEventListener("focus", onRefreshClock);
		window.addEventListener("blur", handleBlur);
		window.addEventListener("mouseout", handleWindowOut);
		window.addEventListener("pointerout", handleWindowOut);
		root.addEventListener("mouseleave", handleRootLeave);
		root.addEventListener("pointerleave", handleRootLeave);
		document.addEventListener("visibilitychange", handleVisibility);
		return () => {
			disposed = true;
			unlistenPointerLeave?.();
			window.clearInterval(intervalId);
			window.removeEventListener("focus", onRefreshClock);
			window.removeEventListener("blur", handleBlur);
			window.removeEventListener("mouseout", handleWindowOut);
			window.removeEventListener("pointerout", handleWindowOut);
			root.removeEventListener("mouseleave", handleRootLeave);
			root.removeEventListener("pointerleave", handleRootLeave);
			document.removeEventListener("visibilitychange", handleVisibility);
		};
	}, [onDismissConfirmation, onPointerLeaveMenu, onRefreshClock]);

	useLayoutEffect(() => {
		const container = containerRef.current;
		if (!container) return;

		const syncHeight = () => {
			const desired = computeDesiredTrayHeight(container, mainRef.current);
			if (desired > 0 && desired !== lastSentHeightRef.current) {
				lastSentHeightRef.current = desired;
				void resizeTrayMenu(desired);
			}
		};

		syncHeight();
		if (typeof ResizeObserver === "undefined") return;
		const observer = new ResizeObserver(syncHeight);
		observer.observe(container);
		if (mainContentRef.current) {
			observer.observe(mainContentRef.current);
		}
		return () => observer.disconnect();
	}, [containerRef, mainRef, mainContentRef]);
}
