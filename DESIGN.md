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

## Overview

**Creative North Star: "The Warm Ledger"**

Agents Manager is a local workbench for native configuration files. Its interface reads like a
well-kept paper ledger under desktop light: warm paper ground, cream cards, hairline rules, and ink
text. The same ledger is bound in warm charcoal for dark mode instead of switching to a cold
blue-black console.

The interface stays quiet so file contents, paths, and destinations carry the weight. A single amber
ink marks the primary action and the current selection; destructive actions use a muted red reserved
for removal and errors. Surfaces are flat and separated by borders and spacing, never by stacked
cards or decorative chrome.

**Key Characteristics:**

- Warm paper and cream surfaces with ink text and hairline borders.
- One amber accent for primary actions and selection state.
- System sans for UI copy and mono only for paths, commands, and machine identifiers.
- Compact desktop rhythm with unmistakable section headings and generous separation above them.
- Light and dark themes share the same token names and semantic roles.

## Colors

A restrained warm neutral palette with one amber accent and functional red and green signals.

### Primary

- **Amber Ink** (`#84500b` light, `#eac17b` dark): the primary button fill, active navigation
  indicator, and focus ring companion. In dark mode it lightens to warm brass so it remains legible
  on charcoal.

### Neutral

- **Warm Paper** (`#f7f6f1` light, `#171815` dark): page background behind the main workspace.
- **Ledger Cream** (`#fffefa` light, `#20211d` dark): cards, panels, menus, and inputs.
- **Side Rail** (`#eeece4` light, `#1b1c18` dark): sidebar and persistent navigation surface.
- **Ink** (`#24231e` light, `#f2efe6` dark): primary text and icons.
- **Muted Ink** (`#625e54` light, `#b0ad9f` dark): secondary descriptions, metadata, and
  placeholders, always on paper or cream to keep contrast readable.
- **Hairline** (`#dcd7c9` light, `#36372f` dark): borders, dividers, and card outlines.
- **Input Line** (`#8c8372` light, `#6b695b` dark): resting form-control borders; focus shifts to
  Amber Ink.
- **Muted Wash** (`#f1eee6` light, `#282923` dark): subdued badges, hover fills, and quiet chips.
- **Selection Wash** (`#f3e2c1` light, `#382f22` dark) with **Selection Ink** (`#68420d` light,
  `#f2cc8b` dark): selected rows, active navigation, and current-item highlights.

### Functional

- **Removal Red** (`#a52c28` light, `#f49690` dark) on **Paper White** (`#fff8f6` light, `#321b18`
  dark): destructive actions, errors, and blocked-state alerts.
- **Confirmation Green** (`#dcfce7` light, `#25372b` dark) with **Deep Green** (`#166534` light,
  `#acdab5` dark): HTTP transport badges and positive status chips.

### Named Rules

**The One Amber Rule.** Amber is reserved for the single primary action per screen and the current
selection; any second primary button breaks the hierarchy.

**The Warm Neutral Rule.** Backgrounds, borders, and secondary text stay warm-tinted in both themes;
never swap to cold gray or pure white.

## Typography

**Display / Body / Label Fonts:** `ui-sans-serif, system-ui, sans-serif` for interface text;
`ui-monospace, SFMono-Regular, Consolas, monospace` only for file paths, commands, server names in
detail rows, and technical values.

### Hierarchy

- **Display** (600 weight, `2.25rem`, `1.25` line-height, `-0.025em` tracking): page titles in
  `PageShell` headers; balanced against a single-sentence description.
- **Title** (600 weight, `1.125rem`, tight tracking): card and panel headings such as `SectionCard`
  titles and selected server names.
- **Section Label** (600 weight, `0.875rem`): sub-section headings inside editors and forms.
- **Body** (400 weight, `0.875rem`, `1.43` line-height): descriptions, field values, and list rows;
  body copy measures roughly 65–75 characters where it wraps in prose blocks.
- **Label** (500 weight, `0.75rem`, `1.33` line-height): badges, metadata, field labels, and helper
  text; muted ink keeps it secondary to values.
- **Mono** (400 weight, `0.75rem`): paths, commands, transport identifiers, and argument lists,
  allowed to wrap at arbitrary points.

## Layout

The desktop shell pairs a persistent left sidebar with a scrollable main workspace. Features use
three page archetypes through shared patterns: inventory/list (`PageShell` with `SectionCard`),
split master-detail (`SplitWorkspace` inside a wide `PageShell`), and focused forms. Pages use a
centered `max-w-7xl` main column with `1rem` horizontal padding and `1.75rem` vertical padding.
Sections separate by `1.5rem` (`space-y-6`), compact pages by `1rem`, and card padding sits at
`1rem`–`1.5rem`. Two-pane workspaces default to a roughly one-third primary pane (minimum near
one-quarter, maximum slightly past half) and stack vertically below `56.25rem` (`900px`). Toolbars
wrap and stack their search field above summary metadata at narrow widths.

Spacing follows a `4px` base scale: `4px` inside tight control groups, `8px` between icon and label,
`12px` inside form fields and dense stacks, `16px` between cards and controls, `24px` above section
headings, and `28px` at page edges. More space sits above a heading than between the heading and its
content.

## Elevation & Depth

Flat, tonal layering is the default. Cards and panels are declared with a hairline border plus a
small soft shadow; menus, dialogs, and toasts step up to a medium or large soft shadow so they read
as floating above the ledger. There are no colored halos, hard offset shadows, or glass effects.

**Shadow Vocabulary**

- **Resting** (`0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)`): cards and section
  panels.
- **Control** (`0 1px 2px 0 rgb(0 0 0 / 0.05)`): buttons, inputs, and selects.
- **Overlay** (`0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)`): dialogs,
  popovers, and toasts.
- **Menu** (`0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)`): select content and
  dropdown menus.

**The Hairline First Rule.** Separate regions with spacing and a 1px border before reaching for a
shadow; never nest cards inside cards.

## Shapes

Corners are gently rounded and consistent with the `0.625rem` base radius: `6px` for small controls
and menu items, `8px` for buttons, inputs, and selects, `10px` for alerts and loading panels, and
`12px` for cards and split-workspace frames. Badges, chips, and status pills use full rounding.
Borders stay `1px` and use the hairline token, shifting to the destructive token only on invalid or
destructive surfaces. Focus is shown with a `2px` amber outline or a `3px` ring at 50% opacity on
form controls. Split panes meet at a draggable hairline handle.

## Components

**Buttons** are compact, medium-weight controls with a `36px` default height and `8px` radius. The
primary variant uses the Amber fill with paper-white text; outline buttons keep a transparent
surface with an input-colored border; ghost buttons are used for selectable list rows and icon
actions; destructive outlined buttons use removal-red text. Hover shifts the fill by tone, focus
draws the ring, disabled states drop to 50% opacity, and icons inherit the 16px stroke size.

**Inputs, selects, and multi-line fields** share the `36px` height, `8px` radius, input-colored
border, and small control shadow. Focus shifts the border to amber and adds a soft ring; labels sit
above the field in muted small text; errors appear inline in removal red. Multi-line fields grow
vertically for multi-line arguments.

**Cards and panels** use the cream surface, `12px` radius, hairline border, and resting shadow.
`SectionCard` headers hold a title on the left and metadata or actions on the right, with an
optional toolbar row beneath; flush variants let lists and rows run edge to edge.

**List rows** stack a primary name, an optional mono description, and compact meta badges or
actions. Dividers use the hairline token; selected catalog rows show the selection wash with
selection ink and an `aria-current` state.

**Badges and chips** are full-rounded pills with a hairline ring. Neutral chips use the muted wash;
HTTP/transport success chips use the green pair; uppercase mono lettering identifies machine values
without introducing extra color.

**Navigation** pairs a 16px line icon with a text label in the sidebar. The active route receives
the selection wash and ink with medium weight; inactive items use muted ink and hover into the
accent wash. Collapsed desktop sidebars keep icons centered.

**Dialogs and alerts** use the cream card surface, `10px`–`12px` radius, overlay shadow, and a
hairline border. Destructive confirmations use removal red only on the confirm action and title;
informational alerts keep body text muted unless blocked or invalid.

**Editors** follow the split-workspace archetype: a compact title-only header pairs scope tabs
(`Global` plus each installed agent) with the search field and the single primary action; selecting
a scope filters the catalog and detail to that scope. The detail pane opens with the server name and
its enabled switch, remove, and save actions, then one row per agent (the file a save writes to, a
plain-text status only when it changes, and that agent's own switch), then the form as inspector
rows with a label column on the left. Catalog rows show the server name and where it is configured,
without badges. Paths and commands are rendered in mono; JSON/YAML/TOML-like code previews use the
diff added/removed tokens for line backgrounds.

## Do's and Don'ts

### Do:

- **Do** use `PageShell` with the shared pattern components and one primary button in the page
  header.
- **Do** route every visible string through the `en` and `pt-BR` catalogs and keep paths, commands,
  and technical identifiers in monospace.
- **Do** use semantic tokens (`bg-card`, `text-muted-foreground`, `border-border`) for both themes;
  dark mode shifts only the token values.
- **Do** use `ConfirmDialog` for destructive actions and toasts for save/remove confirmations.
- **Do** show all four async states (loading, error, empty, populated) and keep hit targets at least
  32–36px tall.

### Don't:

- **Don't** use raw palette colors or hex values in components; never introduce a cold-gray or
  blue-black surface.
- **Don't** nest cards or add decorative gradients, glass blur, gradient text, or hard offset
  shadows.
- **Don't** add a second primary action, resize button heights with arbitrary overrides, or place
  explanatory implementation paths in page descriptions.
- **Don't** use emoji or glyphs as icons; draw icons from the consistent line-icon set.
- **Don't** keep translated text fragments concatenated in components; use complete catalog phrases
  with named placeholders.
