---
version: 1
slug: "src-features-mcps-mcpspage-tsx"
primary_target: "src/features/mcps/McpsPage.tsx"
related_targets: []
---

# Surface brief: MCPs

- Scope: new `/mcps` surface inside the desktop app; manages MCP servers for installed agents
  (global) and registered projects, writing each agent's native MCP file.
- Mode: Operate
- Audience: a single technical user maintaining Claude Code, Codex, and Antigravity configurations
  on Linux.
- Job: see every MCP server in one catalog with its destinations; edit one shared definition once
  for all installed agents; adjust a single agent or project file as a secondary action; add or
  remove servers.
- Constraints: saving writes directly to native files after confirmation (toast) with inline
  validation; destructive removal goes through ConfirmDialog; inherit the incumbent warm-paper/ink
  token world; no changes to the existing agent configuration screens; all visible copy via `en` and
  `pt-BR` catalogs.
- Open decisions: none.

## Mini UI Brief

1. Arquétipo: Split Workspace (catálogo mestre-detalhe) com PageShell `width="wide"`.
2. Ação primária única e posição: botão `Add server` (`variant="default"`) em `PageShell.actions`;
   dentro do editor, salvar usa `variant="outline"` para manter um único CTA primário visível.
3. Hierarquia: em 2 segundos, o catálogo de servidores (nome e agentes, sem comando nem chips) e o
   formulário do servidor selecionado com a configuração global (todos os agentes instalados). Seção
   secundária recolhível lista destinos por agente/projeto para edição individual. Caminhos nativos
   e avisos ficam em texto mono discreto, alertas e confirmações sob demanda.
4. Copy exata (en / pt-BR): título `MCPs` / `MCPs`, sem subtítulo; tabs de escopo `Scopes` /
   `Escopos` com `Global` padrão e abas por agente instalado; CTA `Add server` /
   `Adicionar servidor`; vazio `No MCP servers configured` +
   `Add a server to configure it across every installed agent.` /
   `Nenhum servidor MCP configurado` +
   `Adicione um servidor para configurá-lo em todos os agentes instalados.`; salvar `Save` /
   `Salvar`, remover `Remove` / `Remover`, ambos no cabeçalho do editor, junto do switch `Enabled` /
   `Ativado` (todos os agentes); cada agente tem o próprio switch na linha do seu arquivo. Desligar
   remove o servidor do arquivo ao salvar; se nenhum agente ficar com ele, a definição vai para a
   biblioteca do app e o servidor segue na lista como `Off` / `Desativado`.
5. Patterns reutilizados: `PageShell`, `ActionToolbar`, `SectionCard`, `SplitWorkspace`,
   `ConfirmDialog`, `EmptyState`, `ErrorState`, `LoadingState`, `ListRow` (onde couber), mais
   primitivas shadcn `Button`, `Input`, `Textarea`, `Select`, `Switch`, `Badge`, `Alert`, `Toggle`.

## Direction contract

- **THESIS:** A single MCP catalog whose primary edit writes the shared definition to every
  installed agent at once, and whose secondary edit touches one agent or project native file; the
  category default it refuses is an agent-by-agent file browser.
- **OWN-WORLD:** Inherits the app's warm paper ground, cream cards, hairline borders, ink text,
  amber selection state, and system sans + mono for paths and commands; expressed through plain
  catalog rows, a compact master-detail split, and dense structured forms, never through raw colors
  or a new identity.
- **STORY:** The user sees every MCP server and where it is configured, edits one definition for all
  installed agents, and only descends into a specific agent or project file when that destination
  needs a different value.
- **FIRST VIEWPORT:** compact `PageShell` wide with title `MCPs`, scope tabs (`Global` default plus
  installed agents), search field and the single primary `Add server` action integrated in one
  header row; below it a two-pane workspace: server catalog with names and plain-text agents on the
  left, selected server's editor on the right scoped to the active tab (`Global` edits all installed
  agents; an agent tab edits only that agent's destination files).
- **FORM:** Server catalog (dealt structure 2 of 3, zero-based option 1), seed reference
  `seed:f61a1874bbc81323`.
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review,
  the verdict, DESIGN.md, and every shipping raster carrying its provenance"
