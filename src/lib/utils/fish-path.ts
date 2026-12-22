/** Replace the current user's home prefix for display only. */
export function homeRelativePath(path: string, home?: string): string {
	if (!home) return path;
	const base = home.replace(/[\\/]+$/, "");
	if (!base) return path;
	if (path === base) return "~";
	const next = path.charAt(base.length);
	return path.startsWith(base) && (next === "/" || next === "\\")
		? `~${path.slice(base.length)}`
		: path;
}

/** Abbreviate parent directories like fish's prompt, keeping the final name. */
export function fishPath(path: string, home?: string): string {
	if (!path) return path;
	const separator = path.includes("\\") && !path.includes("/") ? "\\" : "/";
	const trimEnd = (value: string) => value.replace(/[\\/]+$/, "");
	const clean = trimEnd(path);
	if (!clean || /^[A-Za-z]:$/.test(clean)) return path;
	const homePath = home ? trimEnd(home) : "";
	const inHome =
		homePath && (clean === homePath || clean.startsWith(homePath + separator));
	if (inHome && clean === homePath) return "~";
	const relative = inHome ? clean.slice(homePath.length + 1) : clean;
	const parts = relative.split(separator);
	const last = parts.pop();
	const parents = parts.map((part) => {
		if (!part || /^[A-Za-z]:$/.test(part) || part === "~") return part;
		const chars = Array.from(part);
		return part.startsWith(".") && chars.length > 1
			? `.${chars[1]}`
			: (chars[0] ?? part);
	});
	return [...(inHome ? ["~"] : []), ...parents, last ?? ""].join(separator);
}
