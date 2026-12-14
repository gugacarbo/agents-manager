# Grupo 1 — Agentes e adapters

**Base:** `b4faae9` (v0.10.1). **Status: parcial** — trilha 1A concluída; 1B, 1C e 1D pendentes.

## 1A — Claude Code: descoberta, paths e arquivos

Sem achados BLOCKER ou HIGH. Validação: `cargo test -p agents-manager-adapters --locked` (20 verdes)
e sonda descartável em `/tmp` contra os exports públicos do adapter (cenários listados em cada
achado). Nenhum arquivo do repo foi alterado pelo revisor.

### MEDIUM — Detecção inconsistente em instalação parcial/vazia

- `crates/adapters/src/claude_code.rs:26-28` (candidato só `.claude`);
  `crates/adapters/src/lib.rs:56-68`; `crates/core/src/lib.rs:46-55`
  (`detected = config_path.is_some()`).
- Cenário (sonda): home só com `~/.claude.json` ⇒ `detected=false`, mas `list_agent_configs` retorna
  a entrada com `exists=true` e autorizada. `.claude/` vazio ⇒ `detected=true` com todos os arquivos
  `exists=false`. Ou seja, instalação parcial aparece como ausente (filtro/contador usam
  `detected`); diretório vazio aparece como presente.
- Menor correção: incluir `.claude.json` entre os candidatos de detecção — ou derivar `detected` de
  "existe algum arquivo reconhecido". Testes: só `.claude.json` e `.claude/` vazio.

### MEDIUM — Symlinks descobertos como existentes, mas recusados na autorização

- `crates/adapters/src/lib.rs:62-66`, `:190-201`, `:250-257` (descoberta segue symlink) versus
  `:157-174` e `:273-285` (`allowed_config` rejeita qualquer componente symlink).
- Cenário (sonda): `.claude`, `CLAUDE.md` e `skills/<nome>/SKILL.md` via symlink ⇒ `detected=true`,
  `exists=true`, mas `allowed=false` em todos. A recusa é deliberada (segurança); o problema é a
  descoberta sinalizar como utilizável — a leitura posterior falha com `PathNotAllowed` sem sinal no
  adapter.
- Menor correção: marcar/excluir entradas com componente symlink na descoberta (ou alinhar
  `detect`); teste de symlink hoje só existe para Codex
  (`crates/adapters/tests/config_discovery.rs:36-48`).

### MEDIUM — `CLAUDE_CONFIG_DIR` ignorado na descoberta

- `crates/adapters/src/claude_code.rs:27,39-58` (paths fixos sob o `home` injetado);
  `src-tauri/src/commands/mod.rs:76-83` (`home()` só via `BaseDirs`).
- Cenário: usuário com `CLAUDE_CONFIG_DIR` customizado ⇒ Claude não detectado e nenhum arquivo
  descoberto. Lacuna frente ao upstream, não violação da SPEC-0001 (que pressupõe `~/.claude`).
- Menor correção: resolver o diretório uma vez na borda (env com fallback `~/.claude`), mantendo
  `home` injetável nos testes.

### LOW — `~/.claude/rules/*.md` nunca descoberto

- `crates/adapters/src/claude_code.rs:50-58` (global) e `:81-90` (projeto): só `CLAUDE.md` + skills.
  Sonda: `.claude/rules/extra.md` produz zero entradas nos dois escopos.
- Menor correção: `add_children(..., C::Rules, ".claude/rules", false)` nos dois escopos + fixture.

### LOW — Formas inválidas/parciais indistinguíveis de ausência

- `crates/adapters/src/lib.rs:241-243` (`read_dir` com erro ⇒ vazio, sem sinal); `:200`
  (`exists = is_file()`).
- Sonda: `skills` como arquivo comum ou `chmod 000` ⇒ igual a "sem skills"; `settings.json` como
  diretório ⇒ `exists=false`, `allowed=true`. Erro de permissão/forma inválida é silencioso.
- Menor correção: registrar/propagar o erro de leitura de skills e testes para `settings.json`
  diretório e `skills` ilegível.

### LOW — Paths não-UTF-8 degradam detecção e skills

- `crates/adapters/src/lib.rs:66` (`to_str()` ⇒ `None`), `:258-268` (round-trip via
  `to_string_lossy()`), `:199`.
- Sonda: home com byte `0xFF` ⇒ `detected=false` apesar de `.claude/` e `.claude.json` existirem;
  skill com nome não-UTF-8 ⇒ entrada quebrada (`exists=false`, `allowed=false`).
- Menor correção: `to_string_lossy()` também na detecção e entrada da skill construída do `PathBuf`
  original, documentando a limitação de `path: String`.

### Observações e lacunas

- Os dois MCPs globais (`~/.claude.json` e `~/.claude/.claude.json`, `claude_code.rs:41-49`) têm o
  mesmo `label`/categoria; SPEC-0001 os prevê e o sync resolve para `~/.claude.json`
  (`claude_code.rs:102`). Não classificado como achado; a ambiguidade merece atenção da trilha de
  UI.
- Não verificado: comportamento com Claude Code real/`CLAUDE_CONFIG_DIR` ativo (afirmações sobre
  `rules/` baseiam-se nos paths upstream, não na execução da CLI) e renderização na tela (trilhas
  1D/integração).

## 1B — Codex

Sem achados HIGH. Validação: `cargo test -p agents-manager-adapters` (20 verdes) + 8 sondas
descartáveis.

### MEDIUM — Descoberta anuncia como existente o que a autorização rejeita (symlink)

- `crates/adapters/src/lib.rs:56-69`, `:233-270` (descoberta segue symlink) contra
  `:157-174`/`:273-285` (`allowed_config` rejeita). Sonda: `~/.codex`, skill e `SKILL.md`
  symlinkados ⇒ `detected/exists=true`, `allowed_config=None` — tela lista clicável, leitura falha
  com `PathNotAllowed`. Assimetria interna: `safe_sync_target` permite link final de skill para sync
  (`tests/sync_targets.rs:56-60`).
- Menor correção: alinhar os dois lados (descoberta marcar/excluir symlink, ou `allowed_config`
  aceitar link final como o sync já faz) + testes (hoje só há teste de symlink no `config.toml`).

### LOW — Detecção é só "existe `.codex`"

- `codex.rs:26-28`. Sonda: `.codex/` vazio ⇒ `detected=true` com tudo "not found"; `.codex` como
  arquivo ⇒ `detected=false` (correto, sem teste específico do Codex).
- Menor correção: teste "`.codex` é arquivo"; se parcial importar, arquivo âncora ou estado parcial
  em `AgentSummary` (mudança de contrato).

### LOW — Falhas de leitura de skills mascaradas como "nenhuma skill"

- `lib.rs:241-243`, `:255`. Sonda: `skills/` 0o000 ou `SKILL.md` diretório ⇒ omitida
  silenciosamente. Estrutural: `Vec<ConfigFileEntry>` não tem canal de erro (afeta os três
  adapters). Mínimo: log + teste.

### LOW (condicional) — `CODEX_HOME` e paths globais alternativos fora do contrato

- `codex.rs:27,39-57`; `home()` ignora `CODEX_HOME` (usado em perfis em
  `src-tauri/src/codex_accounts.rs:141`). SPEC-0001 define `~/.codex`, logo lacuna de contrato, não
  regressão. Observação a confirmar: listagem global sem `~/.agents/skills/*/SKILL.md` e
  `~/.codex/AGENTS.override.md`, embora projeto os inclua (`codex.rs:79-89`).

### LOW — Home não-UTF-8 reportado como não detectado

- `lib.rs:66`, `:199`. Sonda Unix: home `ho\xffme` com `.codex` ⇒ `detected=false`. Nicho raro;
  `config_path: Option<String>` não representa o path.

### LOW (intencional por spec) — `config.toml` duplicado Settings + MCPs

- `codex.rs:33-48`, `:63-78`. Duas linhas idênticas clicáveis; consumidores tiveram remendos
  tratando `Settings` como `Mcps` (`commands/library.rs:364-372`). Segue SPEC-0001/0002 — decisão de
  consolidação, não defeito.

Lacunas: `.codex` como arquivo; symlinks; `skills/` sem permissão; `config.toml` diretório/TOML
inválido no adapter; home não-UTF-8; precedência de slugs duplicados `.agents/skills` ×
`.codex/skills`.

## 1C — Antigravity

Sem HIGH. Validação: `cargo test -p agents-manager-adapters` (20 verdes); paths conferem com
SPEC-0001/0002; paridade remota (`remote_config.py:248-273`) só por leitura. Lacuna: teste com
`sshd` real não executado (sem `/usr/sbin/sshd`).

### MEDIUM — Detecção desconectada dos arquivos gerenciados

- `antigravity.rs:37` (`detect` só `.gemini/antigravity`) vs. `:43-83` (todos os arquivos fora desse
  subdiretório). Cenário: configs em `.gemini/config/...` sem `.gemini/antigravity/` ⇒ Agentes
  mostra "Not detected" (`AgentsTable.tsx:94`), mas Configs/Biblioteca enxergam a instalação
  (`library.rs:1093`, `push_local_sources` filtra só `exists`). Inversamente, subdir vazio ⇒
  "Detected" sem arquivo gerenciado. Teste `antigravity.rs:174-182` codifica o comportamento
  tratando `.gemini/settings.json` (fallback Antigravity na SPEC-0001) como "só Gemini CLI".
- Menor correção: `detect` considerar ≥1 arquivo global exclusivo (ex.:
  `.gemini/config/config.json`) ou alinhar biblioteca/configs ao marcador e explicitar na UI + teste
  do cenário parcial.

### MEDIUM — Fallback de Settings esconde o legado e ignora invalidade

- `antigravity.rs:13-21`, `:43-50`, `:130`. Ambos `config.json` e `settings.json` existem ⇒ só
  `config.json` aparece; legado invisível. `config.json` inválido/vazio continua preferido (fallback
  só por `is_file()`, sem parse) — `settings.json` válido nunca é exposto. Sem teste de listagem com
  os dois.
- Menor correção: listar os dois quando ambos forem arquivos e/ou só preferir `config.json` se JSON
  legível + testes.

### MEDIUM-LOW — Symlink: três comportamentos diferentes

- `lib.rs:200`/`:255` (`exists` segue link), `lib.rs:65` (`detect` aceita symlink), `lib.rs:273-285`
  (allowlist rejeita). Agravante: `push_local_sources` (`library.rs:1052`) lê `entry.path` direto
  confiando só em `exists` — arquivo via symlink pode ser importado sendo negado pelo editor. Mesmo
  padrão de 1A/1B (causa raiz comum em `lib.rs`).
- Menor correção: `symlink_metadata` em `exists`/`detect`; teste Unix com symlink em arquivo e no
  diretório de detecção.

### LOW — Detecção some com home não-UTF-8

- `lib.rs:66` (`to_str()` ⇒ `None` ⇒ `detected=false` em `crates/core/src/lib.rs:46-57`), enquanto
  entradas usam `to_string_lossy`. Correção: `to_string_lossy()` também em
  `detect_first_existing_dir`. (Mesma causa raiz de 1A/1B.)

Lacunas: sem teste de detecção (arquivo no lugar do diretório, symlink-dir, home
inexistente/não-UTF-8, parcial); sem fixtures com JSON malformado/vazio ou `config.json` como
diretório; adapter não valida conteúdo (`exists` = `is_file`) — "inválido" invisível nesta camada;
sem asserções `exists=false` específicas; `allowed_project_config` testado só com paths Claude.

## 1D — Tela de Agentes

Validação: Vitest 3 verdes; `cargo test -p agents-manager-adapters detect` 9 verdes; e2e visual 3
verdes (sobre fallback não-Tauri); `check:i18n` exit 0. **1 HIGH.**

### HIGH — Detecção diverge das configs reconhecidas (falso negativo em instalação parcial)

- `antigravity.rs:36-38` vs `:40-84`; `claude_code.rs:26-28` vs `:41`; UI
  `AgentsTable.tsx:59-75,80-86`. Só `~/.gemini/config/*` (sem `.gemini/antigravity/`) ou só
  `~/.claude.json` ⇒ tela mostra "Not detected" sem navegação, embora Configs liste as configs
  (`AgentConfigsPage.tsx:70-74`). Inversamente, dir vazio ⇒ "Detected" para página de "Not found".
  Smoke IPC cria os dois artefatos, mascarando.
- Menor correção: candidatos de detecção alinhados a `list_global_configs` (`.gemini/config`;
  `.claude.json` como evidência) ou `detected` derivado de "alguma config global existe".

### MEDIUM — Erros por agente viram "Not detected"

- `lib.rs:62-66`, `crates/core/src/lib.rs:51-56`, `commands/agents.rs:8-10`. Sem permissão, symlink
  quebrado, nome não-UTF-8, `.claude` como arquivo ⇒ idêntico a ausente; `ErrorState` de
  `AgentsPage.tsx:67-86` é praticamente inalcançável em Tauri real (só testado com mock). Correção:
  `to_string_lossy()` + estado tri-state (detected/missing/unavailable+motivo).

### MEDIUM — Fallback não-Tauri apresenta "0 of 3 detected" como fato

- `src/lib/ipc/agents.ts:5-24,30-33`; aviso é nota `text-xs` abaixo da tabela. Dev web/Storybook/e2e
  mostram inventário falso; a cobertura visual/a11y da "Golden Page" nunca viu um agente detectado.
  Correção: `EmptyState` explícito ou badge "Unknown".

### MEDIUM — Copy fixa em inglês na Golden Page; guard de i18n aprova falsamente

- `AgentsPage.tsx:49,57,63,71-72,98-101,120-121`; `AgentsTable.tsx:85,94` (chaves
  `agents.detected/notdetected` existem e não são usadas). `check:i18n` não cobre
  `description=`/`message=`/literais condicionais. Correção: chaves com placeholders + estender o
  guard.

### MEDIUM — Schema Zod não codifica `detected ⇔ configPath ≠ null`

- `src/lib/ipc/schemas.ts:6-11` (sem `refine`); fixture de teste viola o invariante e passa
  (`AgentsPage.test.tsx:66-71`). Payload contraditório vira UI contraditória em vez de `ErrorState`.
  Correção: `refine` no schema + corrigir fixture.

### LOW — Refresh: estado inicial inconsistente; empty-state inalcançável

- `AgentsPage.tsx:41-43,51-57,61-66,113-121`. Botão "Refresh" `disabled` no primeiro carregamento
  sem lábel "Refreshing…"; "No supported agents were returned" inalcançável no caminho real.

Lacunas: sem cobertura de refresh com sucesso/falha-com-dados, `LoadingState` visível, filtro por
status; sem story da página; app Tauri real com HOME sintético não exercitado.

## Integração do grupo

**Causa raiz comum às três trilhas de adapter (1A/1B/1C) + 1D:** descoberta em
`crates/adapters/src/lib.rs` segue symlinks (`is_dir`/`is_file`) enquanto
`allowed_config`/`safe_relative` rejeita qualquer componente symlink, e `detected` deriva só da
existência de um diretório candidato (`to_str()` ⇒ `None` em path não-UTF-8). Resultado: a tela
marca detectado/existente o que a leitura recusa, e marca ausente instalação parcial válida (só
`.claude.json`; configs Antigravity sem `.gemini/antigravity/`). A correção estrutural é única:
descoberta, detecção e autorização compartilharem a mesma regra de "utilizável" (marcar
symlink/não-UTF-8/erro de leitura na entrada, com estado tri-state na UI). Achados de detalhe por
adapter permanecem nos achados próprios (fallback de Settings do Antigravity F2; rendundância
Settings/MCPs do Codex; `CLAUDE_CONFIG_DIR`/`CODEX_HOME` fora do contrato).
