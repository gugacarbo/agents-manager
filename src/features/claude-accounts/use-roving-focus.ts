import { type KeyboardEvent, useState } from "react";

/** Makes a list of readings a single tab stop, with arrow keys moving inside it. */
export function useRovingFocus(count: number) {
	const [current, setCurrent] = useState(0);
	const active = Math.min(current, Math.max(0, count - 1));

	return (index: number) => ({
		tabIndex: index === active ? 0 : -1,
		onFocus: () => setCurrent(index),
		onKeyDown: (event: KeyboardEvent<HTMLElement>) => {
			const target = {
				ArrowRight: index + 1,
				ArrowDown: index + 1,
				ArrowLeft: index - 1,
				ArrowUp: index - 1,
				Home: 0,
				End: count - 1,
			}[event.key];
			if (target === undefined) return;
			event.preventDefault();
			const next = event.currentTarget.parentElement?.children[target];
			if (next instanceof HTMLElement) next.focus();
		},
	});
}
