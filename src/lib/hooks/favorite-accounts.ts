import { useSyncExternalStore } from "react";

const key = "coding-plans-favorite-accounts";
const event = "favorite-accounts-change";
function read() {
	try {
		return localStorage.getItem(key) ?? "[]";
	} catch {
		return "[]";
	}
}
function subscribe(callback: () => void) {
	window.addEventListener(event, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(event, callback);
		window.removeEventListener("storage", callback);
	};
}
export function useFavoriteAccounts() {
	const value = useSyncExternalStore(subscribe, read, () => "[]");
	try {
		const parsed: unknown = JSON.parse(value);
		return Array.isArray(parsed)
			? parsed.filter((item): item is string => typeof item === "string")
			: [];
	} catch {
		return [];
	}
}
export function toggleFavoriteAccount(id: string) {
	try {
		const parsed: unknown = JSON.parse(read());
		const items = Array.isArray(parsed)
			? parsed.filter((item): item is string => typeof item === "string")
			: [];
		localStorage.setItem(
			key,
			JSON.stringify(
				items.includes(id)
					? items.filter((item) => item !== id)
					: [...items, id],
			),
		);
		window.dispatchEvent(new Event(event));
	} catch {
		/* Preserve existing preferences if storage is unavailable. */
	}
}
