import { focusManager, type QueryClient } from "@tanstack/react-query";
import { listenProviderAccountsChanged } from "@/lib/ipc/provider-accounts";
import { providerAccountsQueryKeys } from "./provider-account-queries";

/**
 * TanStack only watches `visibilitychange`, which a webview shown again by the
 * window manager does not always emit; window focus covers that case.
 */
export function registerFocusRefetch(): void {
	focusManager.setEventListener((handleFocus) => {
		const onFocus = () => handleFocus();
		window.addEventListener("focus", onFocus);
		window.addEventListener("visibilitychange", onFocus);
		return () => {
			window.removeEventListener("focus", onFocus);
			window.removeEventListener("visibilitychange", onFocus);
		};
	});
}

/** Re-reads a provider's accounts when the backend says they changed. */
export function registerProviderAccountsSync(
	queryClient: QueryClient,
): Promise<() => void> {
	return listenProviderAccountsChanged((provider) => {
		// An in-flight read is left to finish, so the event cannot restart it.
		void queryClient.invalidateQueries(
			{ queryKey: providerAccountsQueryKeys[provider] },
			{ cancelRefetch: false },
		);
	});
}
