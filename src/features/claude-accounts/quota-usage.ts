export function toUsedPercent(used: number | null | undefined): number | null {
	if (used === null || used === undefined || Number.isNaN(used)) {
		return null;
	}
	return Math.round(used * 10) / 10;
}
