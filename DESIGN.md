---
name: Agents Manager
description: Local desktop control center for native AI coding-agent configuration.
colors:
  primary: "#84500b"
  primary-foreground: "#fffaf0"
  background: "#f7f6f1"
  foreground: "#24231e"
  card: "#fffefa"
  sidebar: "#eeece4"
  secondary: "#eeebe2"
  muted: "#f1eee6"
  muted-foreground: "#625e54"
  accent: "#eae5d9"
  border: "#dcd7c9"
  input: "#8c8372"
  ring: "#996018"
  selection: "#f3e2c1"
  selection-foreground: "#68420d"
  destructive: "#a52c28"
  destructive-foreground: "#fff8f6"
  success: "#dcfce7"
  success-foreground: "#166534"
typography:
  display:
    fontFamily: "ui-sans-serif, system-ui, sans-serif"
    fontSize: "2.25rem"
    fontWeight: 600
    lineHeight: "1.25"
    letterSpacing: "-0.025em"
  title:
    fontFamily: "ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 600
    lineHeight: "1.4"
    letterSpacing: "-0.025em"
  body:
    fontFamily: "ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: "1.43"
    letterSpacing: "0em"
  label:
    fontFamily: "ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 500
    lineHeight: "1.33"
    letterSpacing: "0em"
  mono:
    fontFamily: "ui-monospace, SFMono-Regular, Consolas, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: "1.5"
    letterSpacing: "0em"
rounded:
  sm: "6px"
  md: "8px"
  lg: "10px"
  xl: "12px"
  full: "9999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "16px"
  lg: "24px"
  xl: "28px"
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "36px"
    padding: "0 16px"
  button-outline:
    backgroundColor: "{colors.card}"
    textColor: "{colors.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "36px"
    padding: "0 16px"
  input:
    backgroundColor: "{colors.card}"
    textColor: "{colors.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "36px"
    padding: "0 12px"
  card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.foreground}"
    rounded: "{rounded.xl}"
    padding: "20px"
  badge:
    backgroundColor: "{colors.secondary}"
    textColor: "{colors.foreground}"
    typography: "{typography.label}"
    rounded: "{rounded.full}"
    padding: "4px 10px"
  nav-item:
    backgroundColor: "{colors.selection}"
    textColor: "{colors.selection-foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    height: "40px"
    padding: "0 10px"
---

# Design System: Agents Manager

<!-- impeccable:design-map -->
<!-- prettier-ignore-start -->
Name: Agents Manager
Colors: primary: primary #84500b; neutral: background #f7f6f1; primary: primary-foreground #fffaf0; neutral: foreground #24231e; neutral: card #fffefa; neutral: sidebar #eeece4 (+13 more in the sidecar)
Fonts: ui-sans-serif (display, title, body, label); ui-monospace (mono)
Type sizes: display 2.25rem, title 1.125rem, body 0.875rem, label 0.75rem, mono 0.75rem
Spacing: xs 4px, sm 8px, md 16px, lg 24px, xl 28px
Radius: sm 6px, md 8px, lg 10px, xl 12px, full 9999px
North Star: "The Warm Ledger"
Rules:
- The One Amber Rule. Amber is reserved for the single primary action per screen and the current
- The Warm Neutral Rule. Backgrounds, borders, and secondary text stay warm-tinted in both themes;
- The Hairline First Rule. Separate regions with spacing and a 1px border before reaching for a
Elevation:
- Resting: 0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)
- Control: 0 1px 2px 0 rgb(0 0 0 / 0.05)
- Overlay: 0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)
- Menu: 0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)
Don't:
- Don't use raw palette colors or hex values in components; never introduce a cold-gray or
- Don't nest cards or add decorative gradients, glass blur, gradient text, or hard offset
- Don't add a second primary action, resize button heights with arbitrary overrides, or place
- Don't use emoji or glyphs as icons; draw icons from the consistent line-icon set.
- Don't keep translated text fragments concatenated in components; use complete catalog phrases
Do:
- Do use `PageShell` with the shared pattern components and one primary button in the page
- Do route every visible string through the `en` and `pt-BR` catalogs and keep paths, commands,
- Do use semantic tokens (`bg-card`, `text-muted-foreground`, `border-border`) for both themes;
- Do use `ConfirmDialog` for destructive actions and toasts for save/remove confirmations.
- Do show all four async states (loading, error, empty, populated) and keep hit targets at least
Components (7): Primary Button, Outline Button, Text Input, Section Card, Status Badge, Active Navigation Item, Selected Catalog Row
Full: .impeccable/design-full.md (read a section when you need its detail)
<!-- prettier-ignore-end -->
