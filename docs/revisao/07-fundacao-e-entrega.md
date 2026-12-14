# Grupo 7 — Fundação e entrega

**Base:** `b4faae9` (v0.10.1). **Status: completo** — 7A, 7B, 7C e 7D concluídas.

## 7A — IPC, Specta e bindings

Validação: inventário Rust × builder × bindings (**79 comandos**, conjuntos idênticos, todos com
`#[tauri::command]`+`#[specta::specta]`); `cargo test bindings/ipc_smoke/list_agents_ipc` (3 verdes,
1 ignorado por desenho); Vitest de fronteira (11 verdes); `tsc --noEmit` limpo. Nenhum import
não-tipo de `@/bindings/` nem `invoke()` direto fora de `src/lib/ipc/` (guard coerente).

### MEDIUM — `quotaRefreshIntervalMins: None` ("off") não sobrevive ao round-trip IPC/arquivo

- `domain.rs:511-517`, `preferences.rs:354-373`, `preferences.ts:10`, `quota-refresh.ts:46-48`.
  Mesma causa raiz do HIGH de 6B (registrado aqui como achado de contrato): bindings mostram
  assimetria Serialize/Deserialize (`tauri.ts:177,189`); zod preenche `default(3)`. Correção:
  remover `skip_serializing_if`, manter `default` só p/ legado, ajustar teste, regenerar bindings.

### MEDIUM — Schemas zod majoritariamente sem vínculo compile-time aos bindings

- Padrão correto existe (`schemas.ts:11`, `claude-accounts.ts:31,43,51` com `satisfies`) mas falta
  na maioria (`configs.ts`, `library.ts`, `projects.ts`, `remote-configs.ts`, `environments.ts`,
  contas, `tray.ts`, `preferences.ts`). Rename de campo no Rust não quebra o `tsc`; campo novo é
  stripado em silêncio. Latente concreto: `remote-configs.ts:11-20` restringe `agent` a 2 valores e
  `format` a 2, enquanto o binding usa enums completos — entrada Antigravity/markdown derruba
  `list()` inteiro. Contraria a promessa do ADR-0001:64-69. Correção:
  `satisfies z.ZodType<X_Serialize>` schema a schema.

### MEDIUM — Fronteira inconsistente: retornos sem zod e erros sem normalização em parte dos wrappers

- `configs.ts:43-44,52-57,75-80`, `library.ts:138,147-154`, `projects.ts:17`,
  `remote-configs.ts:55`, `environments.ts:39-45`. `ZodError` sobe intacto (`formatCoreError`
  devolve `Error` sem tocar, `ipc-errors.ts:108-110`); dump estrutural do zod pode aparecer no
  diálogo de SSH. Chamadores atuais mitigam (não é HIGH), mas `architecture.md:50-52` afirma
  normalização que não vale p/ esses caminhos. Correção: padrão uniforme de
  `tray.ts`/`preferences.ts` (parse + `formatCoreError`), ajustando o helper de `ExternalConflict`.

### LOW — Três canais de erro heterogêneos; `String` livre em 35 comandos; eventos fora do Specta

- 36 `CoreError` + 7 `SwitcherError` + 35 `String` (+ `quit_app` sem `Result`). String desconhecida
  vira mensagem final; `SwitcherError` cru dependeria de handler específico (hoje compensado com
  hack de `.code`, `claude-accounts.ts:88-96`). Evento `config-file-changed` sem schema zod no
  consumo (`configs.ts:46-50`) — rename de payload/evento ⇒ watcher nunca dispara, sem log.
  Correção: mapear unitários de `SwitcherError` em `formatCoreErrorMessage`; schema p/ payload +
  `safeParse` nos 3 listeners. `test_specta_builder` duplica manualmente a lista unix
  (`lib.rs:94-136` vs `139-174`) — comando novo só em prod passa no teste de sincronia mas some do
  smoke (fidelidade perdida em silêncio).

Lacunas: `ipc_smoke` cobre 13 de 79 comandos (sem `save_config_file`, projetos CRUD, `remote::*`,
mutações de contas, `tray::*`); sem teste de drift zod×binding nem de payload malformado; gate de
bindings é `#[cfg(unix)]` (alvos de release são só linux/macos).

## 7B — Permissões Tauri e fronteiras

Validação: `check-feature-boundaries` ok (328 arquivos); teste de autostart-em-dev verde; inventário
de plugins = apenas `process`/`updater`/`autostart` (Rust) — **nenhum
`fs`/`shell`/`opener`/`dialog`/`http`**; capabilities idênticas à base; CSP restrita. Positivos: sem
capability remota, pubkey+endpoint HTTPS únicos, sem sinks de XSS (`dangerouslySetInnerHTML`/`eval`
ausentes). Todos os achados exigem pré-condição de código não intencional no WebView (defesa em
profundidade).

### MEDIUM — `autostart:default` concedido ao WebView sem nenhum uso em JS

- `default.json:15`. Plugin usado só do Rust (`preferences.rs`, `lib.rs:345-348`); não há pacote JS
  correspondente. Código no WebView pode chamar `plugin:autostart|enable` direto, sem passar pelo
  fluxo de preferências (parcialmente revertido no próximo startup). Correção: remover a permissão.

### MEDIUM — Capability única p/ `main` e `tray-menu` expande a superfície do popover

- `default.json:5` — mesma capability (com updater/process/autostart) p/ janela principal e popover
  da bandeja, que renderiza dados de provedores externos e não usa nenhum dos três plugins.
  Correção: duas capabilities (tray mínima: `core:event:allow-listen/unlisten` + leituras de
  janela). Ressalva estrutural (F7): capability **não** restringe comandos customizados do app em
  origem local sem app ACL — a fronteira real é a validação no Rust (7A), então o ganho de separar é
  só sobre plugins.

### MEDIUM (preventiva) — Nenhum guardrail valida capabilities nem imports `@tauri-apps/api/*` além de `core`

- `check-feature-boundaries.ts:129-148` não cobre `@tauri-apps/api/window|app|event` nem
  `@tauri-apps/plugin-*` — usos reais fora de `src/lib/ipc/` hoje (`App.tsx:3`,
  `DesktopTitleBar.tsx:1` importam `@tauri-apps/api/window`, guard verde; também em 7C-3). Nenhum
  script referencia `capabilities/`. Um PR futuro com `fs:scope-app`/`shell:allow-execute` passaria
  em todos os gates. Correção: guard `check-capabilities.ts` com allowlist + registrado em
  `validate.ts`; estender o guard de fronteiras.

### LOW — Bundles `:default` concedem mais do que o uso

- `core:default` inclui menu/tray/webview-devtools/image/path não usados (só `getVersion`, `listen`,
  `isMaximized/isFullscreen/minimize/close/setFullscreen/toggleMaximize`, drag-region são usados —
  linhas 8–12 são necessárias e não redundantes); `process:default` concede `allow-exit` além do
  `relaunch` usado; `updater:default` concede `allow-download`/`allow-install` fora do fluxo
  auditado único. Correções: permissões granulares (`core:app:allow-version`, `core:event:allow-*`,
  `core:window:allow-*`, `process:allow-restart`, `updater:allow-check` +
  `allow-download-and-install`), com smoke da janela principal e do popover (granular pode quebrar
  chamadas implícitas em silêncio) e regeneração de schemas via build.

Lacunas: nenhum teste de negação de ACL em runtime; regeneração limpa de `gen/schemas/` não
verificada por build.

## 7C — Testes e guardrails

Validação executada (barata): `check:guards` verde (13 guards); 2 arquivos de teste de guards (33
verdes); probes de falso-verde e bypass confirmadas por execução. Suite completa **não executada** —
nada se afirma sobre ela estar verde/vermelha.

### MEDIUM-ALTA — 11 dos 13 guardrails sem testes; guard que vira no-op passa no CI

- `scripts/guards/` — só `check-naming-conventions` e `check-rust-file-size` têm `*.test.ts`. Um
  guard quebrado (ex.: retorna `[]` sempre) roda sobre código limpo, imprime `ok` e o CI fica verde.
  Correção: 1 caso positivo + 1 negativo por guard sobre as funções exportadas.

### MEDIUM — Quatro brechas de gate confirmadas por execução

- **Falso-verde fora da raiz:** `lib.ts:5` (`ROOT = process.cwd()`) + `walkFiles` vazio ⇒ `cd /tmp`
  roda `(0 files checked)` exit 0 (confirmado nos guards de CSS e fronteiras). Correção: `ROOT` de
  `import.meta.url` + falhar com contagem 0.
- **`--changed` pode rodar zero testes e sair 0:** `validate.ts:79-85` + fallback `base=HEAD` no
  pre-push (`scripts/ci/pre-push:24`); confirmado:
  `No affected test files found, exiting with code 0`. Correção: 0 testes com commits no range ⇒
  suíte completa (ou exigir `origin/main`).
- **`validate:fast` não roda `cargo test`/cobertura/Storybook/e2e/build:** `validate.ts:88-107` vs
  perfil `local` (`:123-129`). Push direto p/ `main` com Rust quebrado só aparece no CI. Correção:
  `cargo test` ao menos dos crates alterados no perfil fast; documentar `fast ≠ gate de merge`.
- **Thresholds só globais (front) e inexistentes (Rust):** `vitest.config.ts:31-36` sem `perFile`;
  `ci.yml:168` `llvm-cov` sem `--fail-under-*`. Módulos críticos sem nenhum teste:
  `LibraryEditor.tsx`, `RemoteConfigBrowser.tsx`, `src/features/openrouter-accounts/` (4 fontes, 0
  testes). Correção: `perFile`/thresholds por diretório + `--fail-under-lines`.

### MEDIUM-BAIXA — Storybook só smoke-render; bypasses de regex/escopo nos guards de estilo/UI

- 0 `play functions` em 36 stories; `.storybook/preview.ts:11-13` força tema dark (regressão de
  clique/teclado/tema claro invisível). Probes executados: prefixos arbitrários (`top-[37px]`,
  `opacity-[0.5]`), `style=\n{{`, `<Button className="h-12">` sem `PageShell`, `PageShell`
  renomeado, `var( --x)` com espaço e arquivos em `src/lib/**`/`App.tsx` fora do escopo escapam dos
  guards (`check-style-drift.ts`, `check-ui-conventions.ts:284`, `check-css-var-usage.ts`).
  Correções: negação genérica `-\[`, `\s*` nas regex, resolver `PageShell` pelo import, escopo
  `src/**` (menos `ui/`/`bindings/`), `play`+`expect` nas stories críticas + variante em tema claro.

### BAIXA — E2E só fallback web-demo; axe parcial; lista de guards hardcoded sem meta-check

- Playwright nunca exercita IPC/Tauri reais (`agents.ts:26-31` fallback); axe só em 4 rotas e só
  `critical|serious`; `GUARD_SCRIPTS` manual (`validate.ts:4-22`) — guard novo não entra no CI até
  alguém editar a lista; passos de paridade local pulados em silêncio se faltar ferramenta.
  Correções: rotas restantes + `moderate` como falha/baseline; teste comparando diretório ×
  `GUARD_SCRIPTS`; paridade sem short-circuit com aviso. (Nota: `architecture.md:114` fala em "onze
  guardrails"; hoje são 13 — drift documental.)

## 7D — CI, empacotamento e release

Validação: testes de `compute-release` (5 verdes); dry-run executado; sonda SemVer executada;
release real `v0.10.1` inspecionado via `gh` (13 assets, `latest.json` completo com 8 plataformas e
assinaturas). Pipeline funcionou no release real, mas há riscos estruturais. **2 HIGH.**

### HIGH — Release calcula sobre o tip de `main`, não sobre o SHA que passou no CI

- `release.yml:20-33`: `workflow_run` dispara ao concluir CI de um SHA, mas `prepare` faz checkout
  de `ref: main`; `workflow_dispatch` ignora a conclusão do CI. Se `main` avançar entre CI e
  release, tag/release nascem de commits sem CI verde. Correção: pinar checkout no SHA gatilho
  (`workflow_run.head_sha || github.sha`) e exigir CI verde no dispatch.

### HIGH — Versão base vem da tag global mais alta, não de ancestral de `HEAD`

- `compute-release.ts:158-166,185-196,22-28`. `--sort=-v:refname` sobre todas as tags; tag
  manual/prerelease/malformada (`v1.2.3-beta.1`, `v1.2.3.4` — casam com o glob) ⇒ erro opaco;
  divergência tag×arquivos é ignorada (bump manual sem tag pode ser rebaixado em silêncio).
  Confirmado por execução: HEAD pai da `v0.10.1` aceita a tag não-ancestral como base. Correção: tag
  só ancestral (`git tag --merged HEAD`), filtro estrito `^v\d+\.\d+\.\d+$`, abortar se tag ≠
  arquivos.

### MEDIUM-ALTA — `Cargo.lock` nunca regenerado nem commitado no bump (travado em 0.9.2); publicação sem verificar `latest.json`; push main+tag não atômico

- `compute-release.ts:123-156`; `release.yml:69`: bump só adiciona 3 arquivos — em `b4faae9`, os 5
  crates do workspace estão `0.9.2` no lock vs `0.10.1` no `Cargo.toml:13`. Builds `--locked`
  quebrariam; CI/release mascaram regenerando em memória. `release.yml:161-187`: `publish` só faz
  `--draft=false`, sem asserir `latest.json`/assets (manifesto parcial serviria quebrado a todos os
  instalados). `release.yml:63-82`: push sem `--atomic`; falha pós-push deixa tag+draft órfãos e
  reexecução falha na criação do release (recuperação manual). Correções: incluir `Cargo.lock` no
  bump (+ `--locked` no build), passo de verificação do manifesto, `push --atomic` +
  reutilizar/limpar release existente.

### MEDIUM — Par de chaves do updater não verificado; Actions flutuantes com segredo; macOS sem notarização

- `release.yml:47-61,144-159` só testa presença (mesma causa raiz de 6D-F4). Actions por tag/branch
  mutável (`checkout@v4`, `rust-toolchain@stable`, `tauri-action@v0`) com
  `TAURI_SIGNING_PRIVATE_KEY` no job e credenciais persistidas do checkout (sem
  `persist-credentials: false`). macOS: zero `APPLE_*`/`signingIdentity`/notarização — Gatekeeper
  barra p/ terceiros (coerente com uso pessoal/Linux-first documentado). Correções: validar par de
  chaves no `prepare`, pinar actions por SHA + `contents: write` restrito, documentar macOS
  não-assinado ou notarizar.

### LOW — Bordas do parser SemVer; gates fora do CI que dispara o release

- `compute-release.ts:20,76-91`: `BREAKING CHANGE:` citado no corpo gera major falso-positivo;
  `feat():` vazio e tipos maiúsculos ignorados (commitlint não cobre título de squash-merge); nenhum
  teste exercita o footer (só `!`). `ci.yml` vs `install-smoke.yml`/`docs-check.yml`: o release só
  espera o workflow `CI`; o commit `[skip ci]` faz a árvore tagueada nunca rodar o gate completo.
  Correções: normalizar tipo p/ lowercase, restringir footer a trailers, testes das bordas;
  transformar install-smoke em job do `CI`.

## Integração do grupo

Comando crítico de ponta a ponta (ex.: `preview_sync` → `apply_sync`, exercitado no `ipc_smoke` com
`MockRuntime`): o contrato TS×Rust está íntegro (**79/79 comandos**, bindings sincronizados, `tsc`
limpo, uso real confinado a `src/lib/ipc/`), mas a metade zod da fronteira não tem vínculo
compile-time na maioria dos wrappers (7A) e o smoke cobre só 13 de 79 comandos — divergência
zod×binding só aparece em runtime, no comando exercitado. Na entrega: um comando pode ter contrato,
permissões adequadas e teste no gate certo (critério do plano), mas o **processo de release** não
garante que o código publicado é o que passou no CI (7D HIGH-1), nem que a versão publicada é a
maior já lançada de forma confiável (7D HIGH-2), nem que o `Cargo.lock` acompanha o bump (7D). E a
ausência de `fs`/`shell` é convenção hoje, não invariante: nenhum gate a verifica (7B/7C).
