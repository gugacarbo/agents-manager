export function toUsedPercent(used: number | null | undefined): number | null {
	if (used === null || used === undefined || Number.isNaN(used)) {
		return null;
	}
	return Math.round(used * 10) / 10;
}

export function toQuotaProgress(used: number | null): number {
	return Math.max(0, Math.min(100, used ?? 0));
}
