const BYTE_UNITS = ["B", "KiB", "MiB", "GiB", "TiB"] as const;
const RATE_UNITS = ["B/s", "KB/s", "MB/s", "GB/s"] as const;
const BINARY_STEP = 1024;
const UNAVAILABLE_VALUE = "—";

function normalizeZero(value: number): number {
	return value === 0 ? 0 : value;
}

function formatScaledUnit(
	value: number,
	units: readonly string[],
	locale: string,
): string {
	if (!Number.isFinite(value)) {
		return UNAVAILABLE_VALUE;
	}
	let scaled = Math.max(0, value);
	let unitIndex = 0;
	while (scaled >= BINARY_STEP && unitIndex < units.length - 1) {
		scaled /= BINARY_STEP;
		unitIndex++;
	}
	const unit = units[unitIndex] ?? units[0] ?? "";
	const formatted = new Intl.NumberFormat(locale, {
		maximumFractionDigits: unitIndex === 0 ? 0 : 1,
	}).format(normalizeZero(scaled));
	return `${formatted} ${unit}`;
}

/** Formats a percentage (0-100) using locale-aware percent formatting. */
export function formatPercent(value: number, locale: string): string {
	if (!Number.isFinite(value)) {
		return UNAVAILABLE_VALUE;
	}
	const normalized = normalizeZero(value) / 100;
	return new Intl.NumberFormat(locale, {
		style: "percent",
		maximumFractionDigits: 1,
	}).format(normalized);
}

/** Formats a byte count using binary IEC units (B, KiB, MiB, GiB, TiB). */
export function formatBytes(bytes: number, locale: string): string {
	return formatScaledUnit(bytes, BYTE_UNITS, locale);
}

/** Formats a byte-per-second throughput using 1024-scaled rate units. */
export function formatRate(bytesPerSec: number, locale: string): string {
	return formatScaledUnit(bytesPerSec, RATE_UNITS, locale);
}

/** Formats power draw in watts with up to one decimal place. */
export function formatWatts(watts: number, locale: string): string {
	if (!Number.isFinite(watts)) {
		return UNAVAILABLE_VALUE;
	}
	const formatted = new Intl.NumberFormat(locale, {
		maximumFractionDigits: 1,
	}).format(normalizeZero(Math.max(0, watts)));
	return `${formatted} W`;
}

/** Formats a temperature in degrees Celsius rounded to whole degrees. */
export function formatTemperature(celsius: number, locale: string): string {
	if (!Number.isFinite(celsius)) {
		return UNAVAILABLE_VALUE;
	}
	const formatted = new Intl.NumberFormat(locale, {
		maximumFractionDigits: 0,
	}).format(normalizeZero(celsius));
	return `${formatted} °C`;
}

/** Formats a decimal number using the given locale and max fraction digits. */
export function formatDecimal(
	value: number,
	locale: string,
	maxFractionDigits = 2,
): string {
	if (!Number.isFinite(value)) {
		return UNAVAILABLE_VALUE;
	}
	return new Intl.NumberFormat(locale, {
		maximumFractionDigits: maxFractionDigits,
	}).format(normalizeZero(value));
}
