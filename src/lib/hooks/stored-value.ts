/**
 * `localStorage` access that keeps a value in memory for this window when the
 * write fails (private mode, quota), so a change is not silently discarded.
 */
const unsaved = new Map<string, string>();

export function readStoredValue(key: string): string | null {
	const pending = unsaved.get(key);
	if (pending !== undefined) return pending;
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

export function writeStoredValue(key: string, value: string): void {
	try {
		localStorage.setItem(key, value);
		unsaved.delete(key);
	} catch {
		unsaved.set(key, value);
	}
}
