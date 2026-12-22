# Surface brief: Projects

- Mode: Operate
- Scope: extend the existing project inventory and configuration navigation.
- Audience: a developer managing local agent configuration.
- Job: register a folder, select a project, inspect its location and open an agent's configuration.
- Constraints: preserve native configuration routes, local registration and removal, existing tokens
  and translations.

## Mini UI Brief

1. Archetype: Split Workspace, stacked on narrow screens.
2. Primary action: Add project in PageShell actions.
3. Hierarchy: project names and paths in the catalog; selected project and agent configuration links
   in the detail pane. Confirm removal.
4. Copy: Projects, Add project, Registered projects, Agent configurations, Remove from list. Empty
   state explains how to register a folder.
5. Patterns: PageShell, SplitWorkspace, EmptyState, ErrorState, LoadingState, ConfirmDialog.
