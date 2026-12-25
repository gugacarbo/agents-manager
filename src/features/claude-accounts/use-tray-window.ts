import { useHotkey } from "@tanstack/react-hotkeys";
import { type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import {
	hideTrayMenu,
	listenTrayPointerLeave,
	resizeTrayMenu,
} from "@/lib/ipc/tray";
import { computeDesiredTrayHeight } from "./tray-menu-utils";

/** Syncs tray popover outside-click/Escape dismissal, confirmation reset, and dynamic content height. */
export function useTrayWindowLifecycle({
	containerRef,
	mainRef,
	mainContentRef,
	hasPendingConfirmation,
	onDismissConfirmation,
}: {
	containerRef: RefObject<HTMLDivElement | null>;
	mainRef: RefObject<HTMLElement | null>;
	mainContentRef: RefObject<HTMLDivElement | null>;
	hasPendingConfirmation: boolean;
	onDismissConfirmation: () => void;
}) {
	const lastSentHeightRef = useRef<number | null>(null);
	useHotkey(
		"Escape",
		() => {
			if (hasPendingConfirmation) onDismissConfirmation();
			else void hideTrayMenu();
		},
		{ ignoreInputs: false, target: window },
	);

	useEffect(() => {
		let disposed = false;
		let unlistenPointerLeave: (() => void) | null = null;
		// Native GTK leave events reset open confirmations; hover styles are pure CSS.
		void listenTrayPointerLeave(() => {
			if (!disposed) onDismissConfirmation();
		}).then((unlisten) => {
			if (disposed) unlisten();
			else unlistenPointerLeave = unlisten;
		});

		const handleBlur = () => {
			onDismissConfirmation();
			if (document.visibilityState === "visible") {
				void hideTrayMenu();
			}
		};
		const handleVisibility = () => {
			if (document.visibilityState !== "visible") {
				onDismissConfirmation();
			}
		};

		window.addEventListener("blur", handleBlur);
		document.addEventListener("visibilitychange", handleVisibility);
		return () => {
			disposed = true;
			unlistenPointerLeave?.();
			window.removeEventListener("blur", handleBlur);
			document.removeEventListener("visibilitychange", handleVisibility);
		};
	}, [onDismissConfirmation]);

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
