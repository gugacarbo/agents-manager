import { Component, type ErrorInfo, type ReactNode } from "react";

interface ErrorBoundaryProps {
	children: ReactNode;
	fallback: (reset: () => void) => ReactNode;
}

/** Keeps a render failure inside its subtree and offers a way to try again. */
export class ErrorBoundary extends Component<
	ErrorBoundaryProps,
	{ failed: boolean }
> {
	override state = { failed: false };

	static getDerivedStateFromError() {
		return { failed: true };
	}

	override componentDidCatch(error: Error, info: ErrorInfo) {
		// Keep the render failure visible in the webview devtools.
		// biome-ignore lint/suspicious/noConsole: intentional diagnostic output for render errors.
		console.error(error, info.componentStack);
	}

	reset = () => this.setState({ failed: false });

	override render() {
		return this.state.failed
			? this.props.fallback(this.reset)
			: this.props.children;
	}
}
