import { useEffect, useState } from "react";

const WIDE_QUERY = "(min-width: 900px)";

export function useIsWideLayout(): boolean {
	const [isWide, setIsWide] = useState(() => {
		if (typeof window === "undefined") return true;
		if (typeof window.matchMedia === "function") {
			return window.matchMedia(WIDE_QUERY).matches;
		}
		return window.innerWidth >= 900;
	});

	useEffect(() => {
		if (
			typeof window === "undefined" ||
			typeof window.matchMedia !== "function"
		) {
			return;
		}
		const query = window.matchMedia(WIDE_QUERY);
		if (!query) return;
		setIsWide(query.matches);
		const onChange = (event: MediaQueryListEvent) => {
			setIsWide(event.matches);
		};
		if (typeof query.addEventListener === "function") {
			query.addEventListener("change", onChange);
			return () => query.removeEventListener("change", onChange);
		}
		query.addListener(onChange);
		return () => query.removeListener(onChange);
	}, []);

	return isWide;
}
