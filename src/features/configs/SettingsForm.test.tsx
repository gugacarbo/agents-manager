import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SettingsForm } from "./SettingsForm";

const token = "hidden-secret-value";
const settings = {
	env: JSON.stringify({ ANTHROPIC_AUTH_TOKEN: token }),
	model: '"opus"',
};

describe("SettingsForm", () => {
	afterEach(() => {
		cleanup();
	});

	it("masks composite values with secrets while reveal is off", () => {
		render(
			<SettingsForm settings={settings} onChange={vi.fn()} reveal={false} />,
		);
		const textarea = screen.getByRole("textbox", {
			name: "env",
		}) as HTMLTextAreaElement;
		expect(textarea.value).not.toContain(token);
		expect(textarea.value).toContain("ANTHROPIC_AUTH_TOKEN");
		expect(textarea.readOnly).toBe(true);
	});

	it("masks env values whose names do not look sensitive", () => {
		render(
			<SettingsForm
				settings={{ env: JSON.stringify({ GITHUB_PAT: token }) }}
				onChange={vi.fn()}
				reveal={false}
			/>,
		);
		const textarea = screen.getByRole("textbox", {
			name: "env",
		}) as HTMLTextAreaElement;
		expect(textarea.value).toBe('{"GITHUB_PAT":"••••••"}');
	});

	it("shows composite values in full when reveal is on", () => {
		render(
			<SettingsForm settings={settings} onChange={vi.fn()} reveal={true} />,
		);
		const textarea = screen.getByRole("textbox", {
			name: "env",
		}) as HTMLTextAreaElement;
		expect(textarea.value).toBe(settings.env);
		expect(textarea.readOnly).toBe(false);
	});
});
