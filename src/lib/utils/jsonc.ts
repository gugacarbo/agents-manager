/** A string literal (kept) or a comment (blanked). */
const TOKEN = /"(?:\\.|[^"\\\n])*"|\/\/[^\n\r]*|\/\*[\s\S]*?\*\//g;

/**
 * Blanks out comments so `JSON.parse` accepts a commented config file, keeping
 * positions (and so error messages) unchanged.
 */
export function stripJsonComments(content: string): string {
	return content.replace(TOKEN, (token) =>
		token.startsWith('"') ? token : token.replace(/[^\n\r]/g, " "),
	);
}

export function hasJsonComments(content: string): boolean {
	return stripJsonComments(content) !== content;
}
