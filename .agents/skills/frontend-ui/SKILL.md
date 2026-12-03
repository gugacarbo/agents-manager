---
name: frontend-ui
description:
  Build and modify frontend UI components, patterns, and feature views using the repository
  component catalog, semantic design tokens, Storybook stories, and architectural guardrails.
---

# Frontend UI Skill

## Required First Step

Before creating or modifying any component in `src/components/` or `src/features/`:

1. Read `docs/context/ui-guidelines.md` for page archetypes, copy budget, visual hierarchy, and
   verification rules.
2. Read `.agents/skills/frontend-ui/references/components.generated.md` to inspect every existing
   pattern, product component, and shadcn/ui primitive.
3. Before writing or refactoring any feature screen (`*Page.tsx`), declare the 5-item **Mini UI
   Brief**: (1) archetype, (2) single primary action and position, (3) hierarchy (visible in 2s vs.
   on demand), (4) exact copy (title, optional description, buttons, empty state), and (5) reused
   patterns.
4. If you added, renamed, or removed components, regenerate the catalog with:
   `bun scripts/generate-ui-catalog.ts`.

## Component Composition Hierarchy

Always compose from the highest applicable layer down, creating a new component only when no higher
layer covers the need:

`Layout/Route -> Pattern -> Product Component -> shadcn Primitive -> Novo componente`

- **Layout/Route (`src/router.tsx`, `src/features/<name>/*Page.tsx`)**: Wire data hooks and arrange
  patterns/components. Every `*Page.tsx` uses `PageShell` as its root and composes `ActionToolbar`,
  `SectionCard`, `SplitWorkspace`, `ListRow`, and `ConfirmDialog` as default page building blocks
  (plus `EmptyState`, `ErrorState`, and `LoadingState`). Keep files at or below 250 lines.
- **Pattern (`src/components/patterns/*.tsx`)**: Reusable multi-part UI compositions (`PageShell`,
  `ActionToolbar`, `SectionCard`, `SplitWorkspace`, `ListRow`, `ConfirmDialog`, `EmptyState`,
  `ErrorState`, `LoadingState`). Must include a sibling `.stories.tsx`.
- **Product Component (`src/components/*.tsx`)**: Domain-specific reusable blocks (cards, editors,
  badges). Must include a sibling `.stories.tsx`.
- **shadcn Primitive (`src/components/ui/*.tsx`)**: Low-level accessible UI primitives (`Button`,
  `Badge`, `Card`, `Resizable`, `CommandPalette`, `Toaster`).

## Copy Budget & Visual Verification

- **Single primary CTA**: At most one visible `Button` with `variant="default"` per screen, placed
  in the `PageShell`/`PageHeader` `actions` slot; use `outline` or `ghost` for secondary actions and
  stick to `size="sm" | "default"` (no arbitrary height/padding overrides).
- **Concise copy**: Keep `PageShell.title` to 1–3 words and optional `PageShell.description` to one
  short sentence (max 90–110 chars) without internal paths or implementation details; use `Tooltip`,
  contextual `Alert`, or confirmation dialogs for operational details.
- **Feedback & confirmations**: Use `toast` (`sonner`) for transient action feedback and
  `ConfirmDialog` for destructive/disruptive confirmations. Use inline `ErrorState` or `Alert` with
  a recovery action for load failures, form validation, or file conflicts (never `window.confirm`).
- **Visual verification**: Passing checks/tests is not enough for UI changes. Inspect rendered views
  via `bun run storybook` or `bun run dev:web` for text density, button hierarchy, standard/narrow
  desktop alignment, and light/dark theme contrast.

## Styling & Design Tokens

- Use semantic tokens defined in `src/index.css` (`bg-background`, `text-foreground`, `bg-card`,
  `border-border`, `bg-primary`, `text-destructive`, `text-muted-foreground`, etc.).
- In `src/features/**` and `src/router.tsx`:
  - Never use inline `style={{ ... }}`.
  - Never use arbitrary Tailwind brackets (`w-[...]`, `h-[...]`, `text-[...]`, `p-[...]`, etc.).
  - Never use raw `<button>` elements; always use `Button` from `@/components/ui/button`.

## Stories, Boundaries & Validation

- Every new `.tsx` file in `src/components/` or `src/components/patterns/` (except `ui/`,
  `index.ts`, `theme-provider.tsx`, `*.test.*`, `*.stories.*`) requires a sibling `.stories.tsx`.
- Respect feature boundaries: import features only through `@/features/<name>` (`index.ts`).
- Never import `@tauri-apps/api/core` inside `src/components/**`, `src/features/**`, or
  `src/router.tsx`; route IPC through `src/bindings/` or `src/lib/`.
- Run `bun scripts/validate.ts guards` after UI edits to verify all guardrails pass.
