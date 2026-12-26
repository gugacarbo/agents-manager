// Sample data only: no provider is connected. Real integration is future work (SPEC-0026).

export type ProviderId = "runzivo" | "runners" | "sengi";

/** Product names, never translated. */
export const PROVIDER_NAMES: Record<ProviderId, string> = {
	runzivo: "Runzivo",
	runners: "runners.io",
	sengi: "Sengi",
};

export const SENGI_PANEL_URL = "https://app.sengi.run/";

/** A connection is near its limit when this fraction (or less) remains. */
const NEAR_LIMIT_REMAINING_RATIO = 0.1;

export type Connection = {
	id: string;
	provider: Exclude<ProviderId, "sengi">;
	name: string;
	authKind: "apiKey" | "oauth";
	used: number;
	limit: number;
	currency: "USD";
	daysToReset: number;
	minutesSinceUpdate: number;
	favorite: boolean;
};

export const MOCK_CONNECTIONS: readonly Connection[] = [
	{
		id: "runzivo:acme",
		provider: "runzivo",
		name: "Acme Labs",
		authKind: "apiKey",
		used: 138,
		limit: 150,
		currency: "USD",
		daysToReset: 6,
		minutesSinceUpdate: 4,
		favorite: true,
	},
	{
		id: "runzivo:beta",
		provider: "runzivo",
		name: "Cliente Beta",
		authKind: "apiKey",
		used: 40,
		limit: 200,
		currency: "USD",
		daysToReset: 1,
		minutesSinceUpdate: 12,
		favorite: false,
	},
	{
		id: "runners:pessoal",
		provider: "runners",
		name: "Pessoal",
		authKind: "oauth",
		used: 58,
		limit: 100,
		currency: "USD",
		daysToReset: 6,
		minutesSinceUpdate: 38,
		favorite: false,
	},
];

export function remainingRatio({ used, limit }: Connection): number {
	return Math.max(0, limit - used) / limit;
}

export function isNearLimit(connection: Connection): boolean {
	return remainingRatio(connection) <= NEAR_LIMIT_REMAINING_RATIO;
}
