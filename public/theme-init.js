// Apply the persisted theme before first paint to avoid a flash of the
// wrong theme (ThemeProvider defaults to dark and reconciles the class
// after mount). External same-origin file: allowed by script-src 'self'
// in tauri.conf.json, unlike an inline script. Vite serves public/ at
// the root in dev (dev:web / tauri dev) and copies it to the dist root
// embedded in the desktop build.
try {
	if (localStorage.getItem("agents-manager-theme") !== "light") {
		document.documentElement.classList.add("dark");
	}
} catch (e) {
	document.documentElement.classList.add("dark");
}
