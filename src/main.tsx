import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { App } from "./App";
import {
	registerFocusRefetch,
	registerProviderAccountsSync,
} from "./lib/hooks/account-sync";
import {
	getQuotaGaugeColors,
	registerTrayGaugeColorSync,
} from "./lib/hooks/quota-gauge-colors";
import {
	getQuotaGaugeThresholds,
	registerTrayGaugeThresholdSync,
} from "./lib/hooks/quota-gauge-thresholds";
import { syncQuotaRefreshIntervalFromPreferences } from "./lib/hooks/quota-refresh";
import {
	enabledWeeklyBottleneckProviders,
	registerTrayWeeklyBottleneckSync,
} from "./lib/hooks/quota-weekly-bottleneck";
import { i18n } from "./lib/i18n";
import { startNativeLanguageSync } from "./lib/ipc/language";
import {
	syncTrayGaugePalettes,
	syncTrayGaugeThresholds,
	syncTrayWeeklyBottleneckProviders,
} from "./lib/ipc/tray";
import "./index.css";
import { reportSmokeReady } from "@/lib/ipc/smoke";

const queryClient = new QueryClient({
	defaultOptions: {
		queries: {
			retry: false,
			staleTime: 30_000,
			refetchOnWindowFocus: false,
		},
	},
});

registerFocusRefetch();
startNativeLanguageSync(i18n);
void registerProviderAccountsSync(queryClient).catch(() => {
	/* Without the event, focus and polling still refresh the accounts. */
});
void syncQuotaRefreshIntervalFromPreferences().catch(() => {
	/* The local mirror stays in use when preferences cannot be read. */
});

// Install smoke: once the mounted UI has received the agents list, tell the smoke test.
// Reuses the page's own query, so no extra IPC call is made. A no-op outside that run.
let smokeReported = false;
queryClient.getQueryCache().subscribe((event) => {
	if (
		smokeReported ||
		event.query.queryKey[0] !== "agents" ||
		event.query.state.status !== "success"
	) {
		return;
	}
	smokeReported = true;
	void reportSmokeReady().catch(() => undefined);
});

registerTrayGaugeColorSync((colors) => syncTrayGaugePalettes(colors));
void syncTrayGaugePalettes(getQuotaGaugeColors()).catch(() => {
	/* Tray sync is best-effort (non-desktop/test environments). */
});

registerTrayGaugeThresholdSync((thresholds) =>
	syncTrayGaugeThresholds(thresholds),
);
void syncTrayGaugeThresholds(getQuotaGaugeThresholds()).catch(() => {
	/* Tray sync is best-effort (non-desktop/test environments). */
});

registerTrayWeeklyBottleneckSync((providers) =>
	syncTrayWeeklyBottleneckProviders(providers),
);
void syncTrayWeeklyBottleneckProviders(
	enabledWeeklyBottleneckProviders(),
).catch(() => {
	/* Tray sync is best-effort (non-desktop/test environments). */
});

const rootElement = document.getElementById("root");
if (!rootElement) {
	throw new Error("Root element #root not found");
}

if (import.meta.env.DEV) {
	window.addEventListener("keydown", (event) => {
		if (
			(event.ctrlKey || event.metaKey) &&
			event.shiftKey &&
			event.key.toLowerCase() === "r"
		) {
			event.preventDefault();
			window.location.reload();
		}
	});
}

createRoot(rootElement).render(
	<StrictMode>
		<I18nextProvider i18n={i18n}>
			<QueryClientProvider client={queryClient}>
				<App />
			</QueryClientProvider>
		</I18nextProvider>
	</StrictMode>,
);
