---
status: accepted
date: 2026-11-26
builds-on: [ADR-0001, ADR-0002, ADR-0003, ADR-0004, ADR-0005]
# prettier-ignore
implemented-by: [crates/core/src/library.rs, crates/core/src/library, src-tauri/src/commands/library.rs, src-tauri/src/commands/library, src/lib/ipc/library.ts, src/features/library]
design-ref: docs/UI-PLAN.md
---

# Gerenciar biblioteca compartilhada opcional e sincronizar configurações entre agentes

## Goal

Permitir que o usuário promova ou crie itens reutilizáveis (`MCPs`, `Skills`, `Rules`, `Settings`)
em uma **biblioteca compartilhada opcional** sob o diretório de dados XDG (`library/`) e os
sincronize seletivamente para agentes e escopos (`Global` / `Project`) com **preview obrigatório de
diff**, uso de **cópia por padrão com symlink opt-in explícito** em Skills locais, **um bloco
gerenciado por item** em Regras (preservando o restante do arquivo), **merge estruturado JSON ↔
TOML** em MCPs e Settings e alerta explícito contra promoção inadvertida de segredos literais.

## Flow

1. O usuário acessa a área `Library` para visualizar itens reutilizáveis existentes ou usa
   **`Promote to library`** a partir de qualquer configuração nativa aberta (`Global` ou `Project`).
2. Se o item promovido contiver prováveis segredos literais (`SecretSpan`), a UI exibe alerta
   explícito recomendando `${VAR}` e exige confirmação antes de gravar o item na biblioteca XDG.
3. Na biblioteca, o usuário edita o item e seleciona os destinos desejados (`AgentKind` +
   `ConfigScope` Global ou `projectId`).
4. Antes de qualquer escrita em destino, o frontend chama `preview_sync(request)` e apresenta o
   **Preview sync**: para cada destino, exibe a estratégia (`symlink`, `copy` ou `merge`), o diff
   entre o conteúdo atual em disco e o arquivo resultante completo, `expectedSha256` e eventuais
   avisos.
5. Ao confirmar `Apply sync`, o backend grava backup rotacionado em XDG dos destinos modificados,
   copia Skills por padrão (symlink apenas com opt-in explícito por destino, sem fallback
   automático), grava o bloco gerenciado de uma Regra ou executa merge atômico (`toml_edit` / JSON
   cirúrgico), atualiza `library/sync-state.json` e retorna o resultado por destino.
6. A UI exibe o status de cada destino vinculado (`In sync`, `Outdated`, `Drifted`, `Not linked` ou
   `Broken symlink`), permitindo inspecionar divergências e ressincronizar com segurança.
7. Na biblioteca local, **Versões anteriores** de um item lista o conteúdo substituído por
   salvamentos anteriores, mostra o diff contra o atual com segredos mascarados e, após confirmação,
   restaura a versão pelo mesmo caminho de salvamento (a atual vira backup). Em Skills, cobre o
   `SKILL.md`. O que um destino continha antes de virar link para a biblioteca não é versão do item.

## Contract

### Layout em disco da biblioteca compartilhada (XDG `ProjectDirs`)

- `library/mcps/<id>.json` — definições normalizadas de servidores MCP reutilizáveis
- `library/skills/<slug>/SKILL.md` (e arquivos auxiliares do diretório da skill)
- `library/rules/<slug>.md` — regras/instruções reutilizáveis
- `library/settings/<slug>.json` — fragmentos estruturados de settings
- `library/sync-state.json` — registro de vínculos
  `{ itemId, targetPath, strategy, lastSyncedSha256, syncedAt, blockSha256? }` (`blockSha256` só em
  Regras; estados antigos sem o campo continuam legíveis)

### Tipos de domínio (`crates/core`) e IPC (`#[specta::specta]` → `src/bindings/tauri.ts`)

- `SyncStrategy`: `"symlink" | "copy" | "merge"`
- `SyncTargetStatus`:
  `"in-sync" | "outdated" | "drifted" | "not-linked" | "broken-symlink" | "unknown"` (destinos SSH
  ficam `unknown`)
- `SyncTarget`:
  `{ agent: AgentKind, scope: ConfigScope, projectId?: string, path: string, status: SyncTargetStatus }`
- `LibraryItem`:
  `{ id: string, category: ConfigCategory, name: string, sourcePath: string, hasLiteralSecrets: boolean, targets: SyncTarget[] }`
- `SyncPreviewItem`:
  `{ targetPath: string, agent: AgentKind, scope: ConfigScope, strategy: SyncStrategy, currentContent: string | null, proposedContent: string, expectedSha256: string | null, changed: boolean, warnings: string[] }`
- `SyncApplyResult`:
  `{ targetPath: string, applied: boolean, strategyUsed: SyncStrategy, backupPath?: string, error?: CoreError }`

- `CoreError`: `MalformedRuleMarkers { path, line }` e `RuleContentHasMarker`

### Blocos gerenciados de Regras

Sincronizar um item `Rules` (local ou SSH; `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` etc.) nunca
substitui o arquivo inteiro. Cada regra ocupa o próprio bloco, com os marcadores em linhas
exclusivas:

```text
<!-- agents-manager:rule <item-id> start -->
conteúdo da regra
<!-- agents-manager:rule <item-id> end -->
```

- `strategy` de Regras é sempre `merge`; a opção de symlink não se aplica.
- Marcadores completos dentro de um bloco de código cercado (` ``` ` ou `~~~`) já fechado são texto
  do usuário, não um bloco.
- O texto fora dos blocos permanece byte a byte (terminadores de linha, BOM, presença ou ausência de
  newline final e modo do arquivo). O bloco usa CRLF quando o arquivo já usa CRLF.
- Status e drift comparam apenas o bloco (terminadores de linha à parte). `expectedSha256` continua
  sendo o hash do arquivo inteiro, verificado de novo imediatamente antes do rename, após o backup.
- Unlink e exclusão do item removem somente o bloco da regra, mesmo que editado (há backup). Um
  symlink criado pelo próprio app para o item da biblioteca é removido inteiro.
- Migração no próximo sync explícito: um symlink do app para a biblioteca vira arquivo regular com o
  bloco; um arquivo cujo hash atual é o registrado no vínculo antigo (escrito inteiro pelo app) vira
  bloco da regra que o escreveu, sem duplicar o texto; nos demais casos o texto do usuário é mantido
  e o bloco é anexado.
- A importação e o `Promote to library` consideram apenas o texto fora dos blocos (SPEC-0012).

### Commands Tauri

- `list_library_items() -> Result<Vec<LibraryItem>, CoreError>`
- `promote_to_library(request: PromoteLibraryRequest) -> Result<LibraryItem, CoreError>`
- `save_library_item(request: SaveLibraryItemRequest) -> Result<LibraryItem, CoreError>`
- `delete_library_item(item_id: String, expectedSha256: Option<String>) -> Result<(), CoreError>`
  (`expectedSha256`: hash do conteúdo exibido ao usuário; ausente quando o item não pode ser lido)
- `list_library_item_versions(item_id: String) -> Result<Vec<ConfigBackup>, CoreError>`
- `read_library_item_version(item_id: String, version_id: String) -> Result<ConfigBackupPreview, CoreError>`
- `restore_library_item_version(item_id: String, version_id: String, expectedSha256: String) -> Result<LibraryItem, CoreError>`
- `preview_sync(request: SyncPreviewRequest) -> Result<Vec<SyncPreviewItem>, CoreError>`
- `apply_sync(request: SyncApplyRequest) -> Result<Vec<SyncApplyResult>, CoreError>`

### Garantias

- **Sem migração obrigatória:** o aplicativo funciona integralmente mesmo com `library/` vazio.
- **Preview obrigatório:** `apply_sync` exige o conjunto de `expectedSha256` obtido de
  `preview_sync`, garantindo que nenhuma escrita ocorra sem diff revisado nem sobre alterações
  externas ocorridas após o preview.
- **Cópia por padrão, symlink opt-in (Skills):** Skills usam `copy` por padrão (inclusive em
  destinos SSH); `symlink` local só ocorre mediante opt-in explícito do usuário por destino. Se o
  symlink optado falhar ou houver destino incompatível, o backend reporta o motivo sem fallback
  automático.

## Edge cases

| #   | WHEN ⟨trigger⟩                                                                                               | THE SYSTEM SHALL ⟨response⟩                                                                                                                                                      |
| --- | ------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | The shared library directory has no items yet                                                                | Render an empty state inviting optional creation or promotion without requiring migration                                                                                        |
| 2   | The user promotes a native item containing detected literal secrets                                          | Display an explicit warning recommending `${VAR}` and require confirmation before storing in `library/`                                                                          |
| 3   | The user applies sync for a Skill to an available target                                                     | Copy by default; only when symlink is explicitly opted in for that destination, create a symlink pointing to the XDG `library/` item and record the link in `sync-state.json`    |
| 4   | Symlink creation fails (unsupported filesystem or conflicting existing target)                               | Report the failure as an error for that target, without automatically falling back to `copy`                                                                                     |
| 5   | The user syncs an MCP item across JSON (`Claude Code` / `Antigravity`) and TOML (`Codex`)                    | Translate the normalized MCP structure JSON ↔ TOML and merge surgically using `toml_edit` / JSON merge                                                                           |
| 6   | Selected targets already match the proposed content (`changed === false`)                                    | Keep `Apply sync` disabled when no target has effective changes                                                                                                                  |
| 7   | A target file changes externally between `preview_sync` and `apply_sync` (`expectedSha256` mismatch)         | Abort writing that target with `CoreError::ExternalConflict` while reporting per-target results                                                                                  |
| 8   | A synced target file is modified outside the app after sync (for Rules: inside the item block)               | Report target status as `Drifted` with actions to inspect diff, resync, or unlink                                                                                                |
| 9   | A target symlink points to a missing library item or path                                                    | Report target status as `Broken symlink` and offer repair or unlink actions                                                                                                      |
| 10  | The user deletes a library item via `delete_library_item`                                                    | Remove the item in `library/`; for Rules, first remove its block from every linked target (local and SSH), as stated in the confirmation; never delete other copied native files |
| 11  | The first sync of a Rule targets a file without its block (existing or not)                                  | Append the block, keeping every existing byte; a file without a final newline stays without one                                                                                  |
| 12  | A Rule already has its block in the target and is synced again                                               | Replace only that block, in place                                                                                                                                                |
| 13  | Several Rules are synced to the same file                                                                    | Keep one independent block per item; status, unlink and deletion of one do not affect the others                                                                                 |
| 14  | The user edits a synced rules file outside every block                                                       | Keep the status `In sync`; the edit is not a conflict                                                                                                                            |
| 15  | The user unlinks a Rule target                                                                               | Back up the file and remove only that item block, over SSH too; a file never converted to blocks is left as it is                                                                |
| 16  | Markers are malformed, nested, duplicated or unclosed                                                        | Fail preview, apply, unlink and deletion with `MalformedRuleMarkers` (path and line) and leave the file untouched; status is `Drifted`                                           |
| 17  | Rule content contains a marker line                                                                          | Refuse save, import, preview and apply with `RuleContentHasMarker`                                                                                                               |
| 18  | A Rule target is a symlink made by the app to the library item                                               | Status stays `In sync`; the next explicit sync replaces the link with a regular file holding the block, leaving the library item unchanged                                       |
| 19  | A Rule target was written whole by an older version and still has the recorded hash                          | Turn that text into the block of the rule that wrote it, without duplicating it                                                                                                  |
| 20  | A Rule target is a symlink the app did not make                                                              | Do not write through it: fail with `PathNotAllowed`                                                                                                                              |
| 21  | An SSH target cannot be reached while unlinking or deleting a Rule whose SSH environment is still registered | Report the error and keep the item and link; an environment no longer registered is skipped                                                                                      |
| 22  | Complete marker pairs appear inside a closed code fence of a rules file                                      | Treat them as the user's text: sync, unlink, deletion and import leave the fenced example as it is                                                                               |
| 23  | A JSON target of an MCP or Settings item already has comments                                                | Edit it in place, keeping comments and untouched text; its status compares the parsed values                                                                                     |
| 24  | The item content changed since it was shown and the user deletes it                                          | Fail with `ExternalConflict` before touching the item or any linked target                                                                                                       |
| 25  | A previous version is restored over content that changed since it was shown                                  | Fail with `ExternalConflict` and keep the item as it is                                                                                                                          |
| 26  | The library source is a remote SSH host                                                                      | Offer no previous versions; the version commands fail without reading or writing                                                                                                 |

## Out of scope

- **Fora da v1:** sincronização remota em nuvem ou push automático em Git, suporte/empacotamento
  para macOS e Windows, tradução/i18n da UI para pt-BR e regressão visual por screenshots.

## Open questions

Nenhum item em aberto (decisões fechadas no brainstorm).

## Definition of Done

```bash
cargo test -p agents-manager-core     # exit 0 — blocos de Regras, migração e SSH (cases 8, 10–21); layout XDG library/, tradução JSON ↔ TOML, symlinks + cópia apenas por opt-in explícito, drift, broken symlink e ExternalConflict (cases 2, 3, 4, 5, 7, 8, 9, 10, 24, 25)
cargo test -p agents-manager-adapters # exit 0 — resolução de destinos de sync por agente e escopo (cases 3, 5)
bun run check                         # exit 0 — Biome + tsc --noEmit + cargo fmt --check + cargo clippy --workspace
bun run check:guards                  # exit 0 — boundaries, tamanho de componente, style drift, stories, TanStack e design system
bun run test:ts                       # exit 0 — empty state da library, alerta de segredos na promoção, preview diff obrigatório, fallback de cópia e estados Drifted/Broken, versões anteriores e exclusão com hash (cases 1, 2, 4, 6, 8, 9, 24, 26)
bun run test:storybook                # exit 0 — stories renderizadas em Chromium
bun run test:e2e                      # exit 0 — fluxo Library → Preview sync → Apply sync e navegação por teclado
python3 scripts/docs-check            # exit 0 — integridade CASA
```

## Human review

- Promover um MCP e uma Skill reais no app desktop (`bun run dev`), revisar o diff de `Preview sync`
  entre Claude Code (JSON) e Codex (TOML), aplicar o sync e confirmar o symlink/merge criado em
  disco.
- Validar que o alerta de segredo literal aparece claramente antes de promover um arquivo com chave
  em `env`.

## Verification

```text
(fill in on close)
```

<!-- Close checklist (single atomic commit):
     [ ] DoD green, evidence recorded above
     [ ] status: implemented + implemented-by with real paths
     [ ] new non-inferable gotchas → AGENTS.md
     [ ] new current state → relevant context chapter
     [ ] scripts/docs-check --emit-index (READMEs regenerated) -->
