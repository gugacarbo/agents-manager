import { useSyncExternalStore } from "react";
import { syncTrayFavorites } from "@/lib/ipc/tray";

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
/** Removes favorite keys that no longer resolve to a known account. */
export function removeFavoriteAccounts(keys: string[]) {
	if (keys.length === 0) return;
	try {
		const parsed: unknown = JSON.parse(read());
		const items = Array.isArray(parsed)
			? parsed.filter((item): item is string => typeof item === "string")
			: [];
		const next = items.filter((item) => !keys.includes(item));
		if (next.length === items.length) return;
		localStorage.setItem(key, JSON.stringify(next));
		window.dispatchEvent(new Event(event));
		void syncTrayFavorites(next).catch(() => {
			/* Ignore IPC sync failures in non-desktop or test environments. */
		});
	} catch {
		/* Preserve existing preferences if storage is unavailable. */
	}
}

export function toggleFavoriteAccount(id: string) {
	try {
		const parsed: unknown = JSON.parse(read());
		const items = Array.isArray(parsed)
			? parsed.filter((item): item is string => typeof item === "string")
			: [];
		const next = items.includes(id)
			? items.filter((item) => item !== id)
			: [...items, id];
		localStorage.setItem(key, JSON.stringify(next));
		window.dispatchEvent(new Event(event));
		void syncTrayFavorites(next).catch(() => {
			/* Ignore IPC sync failures in non-desktop or test environments. */
		});
	} catch {
		/* Preserve existing preferences if storage is unavailable. */
	}
}
