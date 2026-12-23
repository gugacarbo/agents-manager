---
status: accepted
date: 2026-12-02
builds-on: [ADR-0001, ADR-0002, ADR-0003, ADR-0004, ADR-0005, ADR-0006]
implemented-by: [crates/remote/src/remote_config.rs, src-tauri/src/commands/library.rs]
design-ref: docs/UI-PLAN.md
---

# Importar configurações de agentes locais e SSH para a biblioteca compartilhada

> Shared conventions (error envelope, authorization, data access): `docs/context/architecture.md`.
> This spec does not repeat them — it only deviates explicitly when needed.

## Goal

Permitir que o usuário descubra e importe em lote configurações já existentes dos agentes suportados
(**Claude Code**, **Codex** e **Antigravity**) — nos escopos **Global**, **Projetos registrados** e
**Ambientes SSH cadastrados** — diretamente para a biblioteca compartilhada (`library/`), extraindo
**servidores MCP um a um**, cobrindo todas as categorias (`MCPs`, `Skills`, `Rules`, `Settings`),
com resolução de conflitos por item (`Pular`, `Sobrescrever`, `Renomear`), confirmação explícita de
segredos literais e cópia isolada sem vincular os arquivos de origem ao sync. Além disso, estender o
fluxo individual **`Promote to library`** em arquivos MCP para permitir escolher um servidor
específico ou todos.

## Flow

1. Na tela `Library`, o usuário aciona **`Import from agents`**.
2. O backend chama `discover_library_import_candidates()`, varrendo:
   - Configurações **Globais** locais de Claude Code, Codex e Antigravity;
   - Configurações de todos os **Projetos registrados** disponíveis localmente;
   - Configurações globais (MCPs, Settings, Rules e Skills) de todos os **Ambientes SSH
     cadastrados** (`ssh_registry`), em modo estritamente somente-leitura e sem seguir symlinks. Um
     ambiente inacessível gera um aviso e não interrompe a descoberta dos demais.
3. Para arquivos da categoria `mcps` (e `config.toml` do Codex que contenha `[mcp_servers]`), cada
   servidor MCP individual vira um candidato próprio normalizado como
   `{"mcpServers": {"<nome>": { ... }}}`.
4. A UI apresenta o assistente de importação com filtros por **categoria**, **agente** e **origem**
   (`Global`, `Project`, `SSH`), exibindo para cada candidato: nome sugerido, origem, badge de
   status (**New** / **Exists in library** / **Duplicate in selection**) e badge **Contains
   secrets** quando houver segredos literais detectados.
5. O usuário seleciona os candidatos desejados e, para itens existentes ou duplicados na seleção,
   define por item a ação (**Skip** como padrão seguro para existentes, **Overwrite** ou **Rename**
   com nome editável).
6. Se algum item selecionado contiver segredos literais, a UI exibe aviso explícito recomendando
   `${VAR}` e exige confirmação no resumo do lote antes de habilitar **`Import selected`**.
7. Ao confirmar, o frontend chama `import_to_library(request)`. O backend importa os itens para
   `library/` (copiando apenas o conteúdo e arquivos auxiliares de Skills, sem modificar nem
   registrar vínculos em `sync-state.json`) e retorna o resumo por item (`imported`, `overwritten`,
   `skipped`, `failed`).
8. No editor de configurações nativas, ao clicar em **`Promote to library`** em um arquivo MCP com
   servidores detectados, o usuário pode escolher promover **um servidor MCP específico** ou **todos
   os servidores**.

## Contract

### Tipos de domínio (`crates/core/src/domain.rs`) e IPC (`#[specta::specta]` → `src/bindings/tauri.ts`)

- `ImportSourceKind`: `"global" | "project" | "ssh"`
- `ImportConflictStatus`: `"new" | "existing"`
- `ImportConflictAction`: `"skip" | "overwrite" | "rename"`
- `LibraryImportCandidate`:
  `{ candidateId: string, category: ConfigCategory, name: string, slug: string, targetItemId: string, agent: AgentKind, sourceKind: ImportSourceKind, sourceLabel: string, projectId?: string, sshEnvId?: string, sourcePath: string, mcpServerName?: string, conflictStatus: ImportConflictStatus, hasLiteralSecrets: boolean, previewContent: string }`
- `LibraryImportSelection`:
  `{ candidateId: string, category: ConfigCategory, name: string, sourceKind: ImportSourceKind, sourcePath: string, projectId?: string, sshEnvId?: string, mcpServerName?: string, conflictAction: ImportConflictAction, confirmLiteralSecrets?: boolean }`
- `LibraryImportRequest`: `{ items: LibraryImportSelection[] }`
- `LibraryImportItemStatus`: `"imported" | "overwritten" | "skipped" | "failed"`
- `LibraryImportItemResult`:
  `{ candidateId: string, name: string, status: LibraryImportItemStatus, item?: LibraryItem, error?: CoreError }`
- `LibraryImportResult`:
  `{ results: LibraryImportItemResult[], importedCount: number, overwrittenCount: number, skippedCount: number, failedCount: number }`
- `PromoteLibraryRequest`: ganha campo opcional `mcpServerName?: string` (quando informado, promove
  apenas o servidor especificado como `{"mcpServers": {"<mcpServerName>": { ... }}}`).

### Commands Tauri (`src-tauri/src/commands/library.rs`)

- `discover_library_import_candidates() -> Result<Vec<LibraryImportCandidate>, CoreError>`
- `import_to_library(request: LibraryImportRequest) -> Result<LibraryImportResult, CoreError>`
- `promote_to_library(request: PromoteLibraryRequest) -> Result<LibraryItem, CoreError>`
  (atualizado)

### Descoberta SSH somente-leitura (`crates/remote`)

- Estender `remote_config.py` e `crates/remote/src/remote_config.rs` com ação somente-leitura para
  descobrir e ler arquivos globais de **Claude Code**, **Codex** e **Antigravity** (MCPs, Settings,
  Rules e Skills incluindo arquivos auxiliares de Skills), respeitando limite de tamanho, recusando
  symlinks fora de raiz e sem qualquer escrita remota.

### Garantias

- **Cópia pura (sem auto-link):** `import_to_library` nunca altera arquivos de origem nem adiciona
  entradas em `library/sync-state.json`.
- **Segurança de segredos:** nenhum item com `detect_secrets(...)` não vazio é gravado sem
  `confirmLiteralSecrets == Some(true)`.
- **Falha isolada por item:** erro em um item do lote (ex.: segredo sem confirmação, conflito de
  rename duplicado, arquivo removido) reporta `status: "failed"` para aquele item sem abortar os
  demais.

## Edge cases

| #   | WHEN ⟨trigger⟩                                                                                     | THE SYSTEM SHALL ⟨response⟩                                                                                                                           |
| --- | -------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Um arquivo MCP (JSON ou TOML do Codex) define múltiplos servidores em `mcpServers` / `mcp_servers` | Gerar um `LibraryImportCandidate` individual por servidor, normalizado como `{"mcpServers": {"<nome>": { ... }}}`                                     |
| 2   | Um candidato tem o mesmo `category` e `slug` de um item já presente em `library/index.json`        | Marcar `conflictStatus: "existing"`, pré-selecionar ação segura `Skip` e permitir ao usuário escolher `Overwrite` ou `Rename`                         |
| 3   | Dois candidatos selecionados no mesmo lote resolvem para o mesmo `targetItemId` (ex.: 2 agentes)   | Sinalizar duplicata na UI e exigir renomear ou desmarcar um deles antes de concluir (ou reportar erro no duplicado no backend)                        |
| 4   | Um candidato selecionado contém segredos literais detectados (`hasLiteralSecrets === true`)        | Exibir badge `Contains secrets`, exigir confirmação explícita no resumo e retornar `SecretConfirmationRequired` se não confirmado                     |
| 5   | O usuário importa uma Skill local ou via SSH que possui arquivos auxiliares na pasta               | Copiar `SKILL.md` e os arquivos auxiliares para `library/skills/<slug>/` sem seguir symlinks e sem alterar o diretório de origem                      |
| 6   | Um ambiente SSH cadastrado está inacessível durante `discover_library_import_candidates`           | Descobrir normalmente as origens locais (`Global` + `Project`) e os demais ambientes, registrando um aviso para o inacessível sem falhar a descoberta |
| 7   | Um item é importado com `conflictAction: "overwrite"`                                              | Substituir o conteúdo do item existente em `library/` mantendo `index.json` consistente e sem criar/remover vínculos de sync                          |
| 8   | Um item é importado com `conflictAction: "rename"` usando um novo nome válido                      | Criar um novo item em `library/` sob o novo slug sem alterar o item existente                                                                         |
| 9   | O usuário clica em `Promote to library` em um arquivo MCP com múltiplos servidores                 | Permitir escolher um servidor específico (`mcpServerName`) ou promover todos os servidores do arquivo                                                 |
| 10  | Não há candidatos descobertos ou nenhum candidato corresponde aos filtros ativos na UI             | Renderizar estado vazio informativo no assistente mantendo o botão de importação desabilitado                                                         |
| 11  | Um arquivo de Regras contém blocos gerenciados (SPEC-0003), em importação ou `Promote to library`  | Importar só o texto fora dos blocos, sem os marcadores; ignorar o arquivo se nada restar e avisar se os marcadores forem inválidos                    |

## Open questions

Nenhum item em aberto (decisões fechadas via `/grill-me`).

## Definition of Done

```bash
cargo test -p agents-manager-core   # exit 0 — extração 1-a-1 de MCPs JSON/TOML, conflitos Skip/Overwrite/Rename, segredos, skills com auxiliares e promote individual; blocos gerenciados fora da importação (cases 1, 2, 3, 4, 5, 7, 8, 9, 11)
cargo test -p agents-manager-remote # exit 0 — descoberta SSH somente-leitura de MCPs, Settings, Rules e Skills incluindo Antigravity e recusa de symlinks (cases 5, 6)
cargo test --workspace              # exit 0 — comandos IPC Tauri, bindings tauri-specta atualizados e smoke tests (cases 1–9)
bun run check                       # exit 0 — Biome + tsc --noEmit + cargo fmt --check + cargo clippy --workspace
bun run check:guards                # exit 0 — boundaries, tamanho de componente, style drift, stories, TanStack e design system
bun run test:ts                     # exit 0 — testes do assistente LibraryImport, filtros, conflitos, segredos, estado vazio e PromoteButton MCP individual (cases 1, 2, 3, 4, 9, 10)
bun run test:storybook              # exit 0 — stories renderizadas em Chromium
bun run build:web                   # exit 0 — build de produção Vite
python3 scripts/docs-check          # exit 0 — integridade CASA
```

## Human review

- Abrir a tela `Library` no app desktop (`bun run dev`), clicar em `Import from agents`, filtrar por
  categoria/agente/origem, importar MCPs individuais e uma Skill (incluindo via SSH cadastrado se
  disponível) e validar que os arquivos de origem permanecem intocados e que o sync posterior faz
  deep-merge corretamente.

## Verification

```text
(fill in on close)
```
