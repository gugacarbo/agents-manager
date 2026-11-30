import type { DesktopQuotaProfile_Serialize } from "@/lib/claude-accounts";

type LabelProfile = Pick<DesktopQuotaProfile_Serialize, "id" | "is_default"> & {
	state: Pick<DesktopQuotaProfile_Serialize["state"], "account">;
};

export function desktopAccountLabel({ id, is_default, state }: LabelProfile) {
	const label =
		state.account?.email?.trim() || state.account?.display_name.trim() || id;
	if (is_default) return `${label} (default)`;
	return label === id ? id : `${label} (${id})`;
}
