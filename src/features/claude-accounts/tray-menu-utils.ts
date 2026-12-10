const TRAY_MENU_MAX_HEIGHT = 400;

export function computeDesiredTrayHeight(
	container: HTMLElement,
	main: HTMLElement | null,
): number {
	const containerOverflow = Math.max(
		0,
		container.scrollHeight - container.clientHeight,
	);
	const mainOverflow = main
		? Math.max(0, main.scrollHeight - main.clientHeight)
		: 0;
	return Math.min(
		TRAY_MENU_MAX_HEIGHT,
		Math.ceil(container.offsetHeight + containerOverflow + mainOverflow),
	);
}
