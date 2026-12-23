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

	const confirmDiscard = useCallback(() => {
		dirtyRef.current = false;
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
