/** One quota window of a tray account card, in display-neutral (used percent) terms. */
export interface TrayQuotaWindow {
	/** Short left label, e.g. `5h session`, `7d week`, `Auto 7d`. */
	label: string;
	/** Full label used in the hover detail when it differs from `label`. */
	hoverLabel?: string;
	/** Used percent (0–100), or null when unavailable. */
	used: number | null;
	/** ISO reset timestamp, or null when unknown. */
	resetAt?: string | null;
	/** Include the calendar date in the hover reset clock (weekly windows). */
	includeDateInHover?: boolean;
}

/** Locale-independent account status; the card translates it via `accounts.status.*`. */
type TrayPlanStatus = "ready" | "loginRequired" | "unavailable";

/** Provider-neutral view model rendered by the single tray account card. */
export interface TrayAccountData {
	/** Stable id used for account lookups (`data-account-id`). */
	id: string;
	/** Account name shown in the header. */
	label: string;
	/** Secondary identity under the name (usually the email), omitted when it repeats the label. */
	email?: string | null;
	/** Plan badge text; omit the badge entirely when null/undefined. */
	plan?: string | null;
	/** Plan badge status; omit when undefined. */
	planStatus?: TrayPlanStatus;
	/** Already-translated problem description with next step, shown instead of a generic warning. */
	problemLabel?: string | null;
	/** Active account highlight (Claude switcher). */
	active?: boolean;
	hasProblem?: boolean;
	stale?: boolean;
	windows: TrayQuotaWindow[];
}

export interface TrayAccountItemSwitchProps {
	isSwitching: boolean;
	isConfirmingSwitch: boolean;
	confirmPrompt: string;
	confirmActionLabel: string;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch: (accountId: string) => void;
	onCancelSwitch: () => void;
}
