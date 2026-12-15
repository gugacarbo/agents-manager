import "@testing-library/jest-dom/vitest";
import { configure } from "@testing-library/react";
import { i18n } from "@/lib/i18n";

// Async queries (findBy/waitFor) default to 1000ms, which flakes under
// parallel coverage load (~1.4s observed). 5s tolerates scheduler jitter
// without masking genuinely hung renders.
configure({ asyncUtilTimeout: 5000 });

// Pin English for the whole suite so results never depend on the machine locale;
// pt-BR scenarios opt in explicitly.
void i18n.changeLanguage("en");

Object.defineProperty(window, "scrollTo", {
	value: () => {},
	writable: true,
});

if (typeof globalThis.ResizeObserver === "undefined") {
	globalThis.ResizeObserver = class ResizeObserver {
		observe() {}
		unobserve() {}
		disconnect() {}
	};
}

if (typeof Element !== "undefined") {
	if (!Element.prototype.hasPointerCapture) {
		Element.prototype.hasPointerCapture = () => false;
	}
	if (!Element.prototype.setPointerCapture) {
		Element.prototype.setPointerCapture = () => {};
	}
	if (!Element.prototype.releasePointerCapture) {
		Element.prototype.releasePointerCapture = () => {};
	}
	if (!Element.prototype.scrollIntoView) {
		Element.prototype.scrollIntoView = () => {};
	}
}
