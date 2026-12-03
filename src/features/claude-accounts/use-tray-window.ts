import { type RefObject, useEffect, useLayoutEffect, useRef } from "react";
import { hideTrayMenu, resizeTrayMenu } from "@/lib/tray";
import { computeDesiredTrayHeight } from "./tray-menu-utils";

/** Syncs tray popover clock, outside-click/Escape dismissal, and dynamic content height. */
export function useTrayWindowLifecycle({
	containerRef,
	mainRef,
	mainContentRef,
	hasPendingConfirmation,
	onDismissConfirmation,
	onRefreshClock,
}: {
	containerRef: RefObject<HTMLDivElement | null>;
	mainRef: RefObject<HTMLElement | null>;
	mainContentRef: RefObject<HTMLDivElement | null>;
	hasPendingConfirmation: boolean;
	onDismissConfirmation: () => void;
	onRefreshClock: () => void;
}) {
	const lastSentHeightRef = useRef<number | null>(null);

	useEffect(() => {
		const handleBlur = () => {
			onDismissConfirmation();
			if (document.visibilityState === "visible") {
				void hideTrayMenu();
			}
		};
		const handleVisibility = () => {
			if (document.visibilityState === "visible") {
				onRefreshClock();
			} else {
				onDismissConfirmation();
			}
		};
		const onKeyDown = (event: KeyboardEvent) => {
			if (event.key !== "Escape") return;
			event.preventDefault();
			if (hasPendingConfirmation) {
				onDismissConfirmation();
			} else {
				void hideTrayMenu();
			}
		};

		const intervalId = window.setInterval(onRefreshClock, 30_000);
		window.addEventListener("focus", onRefreshClock);
		window.addEventListener("blur", handleBlur);
		document.addEventListener("visibilitychange", handleVisibility);
		window.addEventListener("keydown", onKeyDown);
		return () => {
			window.clearInterval(intervalId);
			window.removeEventListener("focus", onRefreshClock);
			window.removeEventListener("blur", handleBlur);
			document.removeEventListener("visibilitychange", handleVisibility);
			window.removeEventListener("keydown", onKeyDown);
		};
	}, [hasPendingConfirmation, onDismissConfirmation, onRefreshClock]);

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
