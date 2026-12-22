import { useEffect, useRef } from "react";
import { hasErrors, type ServerFieldErrors } from "./mcp-validation";

/** Brings the first invalid field into view and focus after a failed save. */
export function useFocusFirstError(errors: ServerFieldErrors) {
	const ref = useRef<HTMLElement>(null);
	useEffect(() => {
		if (!hasErrors(errors)) return;
		ref.current?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
	}, [errors]);
	return ref;
}
