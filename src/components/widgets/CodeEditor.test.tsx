import { EditorView } from "@codemirror/view";
import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { CodeEditor } from "./CodeEditor";

const crlf = '{\r\n"a": 1,\r\n"b": 2,\r\n"token": "secret-value"}';

function viewOf(container: HTMLElement) {
	const dom = container.querySelector<HTMLElement>(".cm-editor");
	return EditorView.findFromDOM(dom as HTMLElement) as EditorView;
}

describe("CodeEditor with CRLF content", () => {
	it("masks a secret near the end instead of throwing", () => {
		const startByte = crlf.indexOf("secret-value");
		const { container } = render(
			<CodeEditor
				value={crlf}
				secretSpans={[{ startByte, endByte: startByte + 12, kind: "token" }]}
			/>,
		);
		expect(container.textContent).toContain("••••••");
		expect(container.textContent).not.toContain("secret-value");
		expect(container.textContent).toContain('"token"');
	});

	it("keeps CRLF line endings when the text is edited", () => {
		const onChange = vi.fn();
		const { container } = render(
			<CodeEditor value={crlf} onChange={onChange} />,
		);
		viewOf(container).dispatch({ changes: { from: 0, insert: " " } });
		expect(onChange).toHaveBeenCalledWith(` ${crlf}`, expect.any(String));
		expect(onChange.mock.calls[0]?.[1]).not.toContain("secret-value");
	});

	it("keeps the same view when new spans arrive", () => {
		const { container, rerender } = render(
			<CodeEditor value="a" secretSpans={[]} />,
		);
		const view = viewOf(container);
		rerender(<CodeEditor value="a" secretSpans={[]} />);
		expect(viewOf(container)).toBe(view);
	});
});
