import { useCallback, useEffect, useState } from "react";
import {
	getTrayIconState,
	listenTrayIconState,
	setPrimaryTrayAccount,
	syncTrayFavorites,
	type TrayIconState,
	toggleExtraTrayIcons,
} from "@/lib/ipc/tray";

const initialState: TrayIconState = {
	primaryAccountKey: null,
	effectivePrimaryAccountKey: null,
	extrasExpanded: false,
	canExpandExtras: false,
};

/** Keeps the tray popover synchronized with backend primary-icon selection and extra-icon toggle state. */
export function useTrayIconState(favorites: string[]) {
	const [trayIconState, setTrayIconState] =
		useState<TrayIconState>(initialState);
	const favoritesSignature = favorites.join("\0");

	useEffect(() => {
		let cancelled = false;
		void getTrayIconState()
			.then((next) => {
				if (!cancelled) setTrayIconState(next);
			})
			.catch(() => {});

		let unlisten: (() => void) | undefined;
		void listenTrayIconState((next) => {
			if (!cancelled) setTrayIconState(next);
		})
			.then((dispose) => {
				if (cancelled) {
					dispose();
				} else {
					unlisten = dispose;
				}
			})
			.catch(() => {});

		return () => {
			cancelled = true;
			unlisten?.();
		};
	}, []);

	useEffect(() => {
		let cancelled = false;
		const keys = favoritesSignature ? favoritesSignature.split("\0") : [];
		void syncTrayFavorites(keys)
			.then((next) => {
				if (!cancelled) setTrayIconState(next);
			})
			.catch(() => {});
		return () => {
			cancelled = true;
		};
	}, [favoritesSignature]);

	const selectPrimaryAccount = useCallback(
		(accountKey: string) => {
			const nextKey =
				trayIconState.primaryAccountKey === accountKey ? null : accountKey;
			void setPrimaryTrayAccount(nextKey)
				.then((next) => setTrayIconState(next))
				.catch(() => {});
		},
		[trayIconState.primaryAccountKey],
	);

	const toggleExtras = useCallback(() => {
		void toggleExtraTrayIcons()
			.then((next) => setTrayIconState(next))
			.catch(() => {});
	}, []);

	return {
		trayIconState,
		selectPrimaryAccount,
		toggleExtras,
	};
}
