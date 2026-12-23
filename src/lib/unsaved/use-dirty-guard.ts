import { useCallback, useEffect, useRef, useState } from "react";

/** Mirrors an editor's dirty state into the page guard until it unmounts. */
export function useReportDirty(
	dirty: boolean,
	onDirtyChange: (dirty: boolean) => void,
) {
	useEffect(() => {
		onDirtyChange(dirty);
		return () => onDirtyChange(false);
	}, [dirty, onDirtyChange]);
}

/** Switching layouts remounts editors, so hold it while a draft is unsaved. */
export function useGuardedLayout(isWide: boolean, guard: DirtyGuard) {
	const [layout, setLayout] = useState(isWide);
	if (layout !== isWide && !guard.isDirty()) setLayout(isWide);
	return layout;
}

export type DirtyGuard = ReturnType<typeof useDirtyGuard>;

/** Holds back actions that would discard an unsaved draft. */
export function useDirtyGuard() {
	const [discardOpen, setDiscardOpen] = useState(false);
	const dirtyRef = useRef(false);
	const pendingActionRef = useRef<(() => void) | null>(null);

	const setDirty = useCallback((value: boolean) => {
		dirtyRef.current = value;
	}, []);

	const isDirty = useCallback(() => dirtyRef.current, []);

	const requestAction = useCallback((action: () => void) => {
		if (!dirtyRef.current) {
			action();
			return;
		}
		pendingActionRef.current = action;
		setDiscardOpen(true);
	}, []);

	// The draft stays dirty until its editor reports otherwise: an action may
	// leave it on screen, for instance when the next file fails to open.
	const confirmDiscard = useCallback(() => {
		setDiscardOpen(false);
		const action = pendingActionRef.current;
		pendingActionRef.current = null;
		action?.();
	}, []);

	const cancelDiscard = useCallback(() => {
		pendingActionRef.current = null;
		setDiscardOpen(false);
	}, []);

	return {
		discardOpen,
		setDirty,
		isDirty,
		requestAction,
		confirmDiscard,
		cancelDiscard,
	};
}
