import { type RefObject, useEffect, useState } from "react";

/** Reports whether the tray's scrolling region still has content below the fold. */
export function useTrayScrollFade(
	mainRef: RefObject<HTMLElement | null>,
	contentRef: RefObject<HTMLDivElement | null>,
): boolean {
	const [hasMoreBelow, setHasMoreBelow] = useState(false);

	useEffect(() => {
		const main = mainRef.current;
		if (!main) return;
		const update = () => {
			const remaining = main.scrollHeight - main.scrollTop - main.clientHeight;
			setHasMoreBelow(remaining > 1);
		};
		update();
		main.addEventListener("scroll", update, { passive: true });
		if (typeof ResizeObserver === "undefined") {
			return () => main.removeEventListener("scroll", update);
		}
		const observer = new ResizeObserver(update);
		observer.observe(main);
		if (contentRef.current) observer.observe(contentRef.current);
		return () => {
			main.removeEventListener("scroll", update);
			observer.disconnect();
		};
	}, [mainRef, contentRef]);

	return hasMoreBelow;
}
