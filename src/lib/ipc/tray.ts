import { listen } from "@tauri-apps/api/event";
import { commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";

export async function openMainWindow(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.openMainWindow();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function hideTrayMenu(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.hideTrayMenu();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function resizeTrayMenu(height: number): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.resizeTrayMenu(Math.round(height));
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function toggleTrayMenu(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.toggleTrayMenu();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function quitApp(): Promise<void> {
	if (!isTauriRuntime()) return;
	try {
		await commands.quitApp();
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function listenTrayPointerLeave(
	onLeave: () => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("tray-menu-pointer-leave", () => {
		onLeave();
	});
}
