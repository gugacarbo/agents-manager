# Arquitetura

Visão atual das fronteiras arquiteturais do `agents-manager`. Decisões históricas e justificativas
permanecem nas ADRs em `docs/adr/`.

## Cargo Workspace em Rust

O `Cargo.toml` raiz define um workspace Rust (edition 2024) com cinco membros e lints globais
estritos (`unsafe_code = "forbid"`, `unwrap_used = "deny"`, `expect_used = "deny"`,
`dbg_macro = "deny"`, `print_stdout = "deny"`):

- `crates/core` (`agents-manager-core`): concentra tipos de domínio compartilhados no IPC
  (`domain.rs`), erros tipados (`CoreError` em `error.rs`), leitura/escrita atômica com SHA-256,
  backup rotacionado e detecção de segredos (`config.rs`), edição estrutural JSON/TOML
  (`structured.rs`), registro de projetos (`projects.rs`), biblioteca compartilhada e links de
  sincronização (`library.rs`, com origem configurável Local ou SSH em `library-source.json`
  enquanto `sync-state.json` e backups locais permanecem isolados em `data_dir()` XDG) e
  preferências (`preferences.rs`), mantendo o núcleo agnóstico a sistema operacional.
- `crates/adapters` (`agents-manager-adapters`): implementa a trait `AgentAdapter` (`Send + Sync`)
  para **Claude Code**, **Codex** e **Antigravity** (`claude_code.rs`, `codex.rs`,
  `antigravity.rs`), além de `resolve_sync_target`. Adapters recebem os diretórios por parâmetro
  (`AgentRoots`: home e diretório de configuração opcional; `ConfigDirs` associa cada override ao
  seu agente) e nunca leem `$HOME` diretamente.
- `crates/adapters/src/manifest.rs` é a tabela única (agente, escopo, categoria, path relativo,
  tipo) da descoberta local, dos alvos de sincronização e do script remoto. Path novo entra só ali.
  A lista de agentes vem de `all_adapters()`. O adapter só declara identidade (`kind`, `name`), os
  diretórios próprios (`config_dirs`) e, se houver, o que o override substitui (`config_prefix`);
  detecção (`detect.rs`), descoberta, fallback e sincronização (`discovery.rs`) saem da tabela, sem
  `match` por agente. `FallbackFile` é listado e sincronizado, mas não prova que o agente existe; as
  linhas `shared()` (pastas lidas por várias ferramentas, como `~/.agents/skills`) também não.
- Na tela MCPs, desligar um servidor o remove do arquivo do agente. Antes de sair do último agente,
  a definição vai para a biblioteca (`src/features/mcps/mcp-library.ts`), e a lista une arquivos e
  biblioteca. Só "Remover" no escopo Global apaga também a cópia. O estado "desativado" que já
  estiver nos arquivos é lido no formato nativo: Codex lê `enabled = false`; Antigravity só lê
  `disabled: true`; Claude Code ignora ambos e só respeita `deniedMcpServers` no `settings.json` do
  mesmo escopo (`src/features/mcps/mcp-deny.ts`).
- Na visualização de projetos, os switches preservam a definição usando o estado nativo do agente.
  Quando esse estado está indisponível, a interface pede a escolha entre remover e remover com cópia
  na biblioteca. Remoções e substituições exibem os arquivos afetados antes da gravação.
- `crates/remote` (`agents-manager-remote`): encapsula o registro de ambientes e o transporte
  OpenSSH sem shell (`ssh.rs`), bem como as escritas atômicas restritas a alvos fechados da
  biblioteca e da sincronização (`remote_config.rs`, `remote_config.py`), reutilizando DTOs e
  `CoreError` de `crates/core` e a tabela de paths de `crates/adapters`.
- `crates/claude-accounts` (`agents-manager-claude-accounts`): implementa o switcher unificado de
  contas, cotas e importação de sessões do Claude Desktop no diretório padrão (`desktop.rs`,
  `snapshots.rs`, `sessions.rs`, `spaces.rs`, `ssh_import.rs`, `source.rs`, `switcher.rs` e
  `process.rs` no Linux), isolando controle de processos, descriptografia local, HTTP e descoberta
  SSH do núcleo.
- `src-tauri`: mantém o shell desktop **Tauri v2**, handlers IPC em `src-tauri/src/commands/`,
  estado em runtime (`watcher.rs`, `sync_preview.rs`, `preferences_state.rs`), bandeja do sistema
  (`tray.rs`, `sni_tray.rs`, persistência de posição em `tray-position.json` e extensão opcional
  GNOME Shell 50 em `extras/gnome-extension/`), resolução XDG via `directories` e capabilities
  restritas em `src-tauri/capabilities/main.json` e `src-tauri/capabilities/tray-menu.json`. Os
  comandos do app são declarados no `AppManifest` (`src-tauri/build.rs` lê os `allow-*` de
  `main.json`): comando novo entra em `main.json` e, só se o popover o chamar, em `tray-menu.json`;
  `check:guards` confere os dois.

## Fronteira IPC Tauri v2 e `tauri-specta`

- Exponha comandos do backend exclusivamente em `src-tauri/src/commands/` com `#[tauri::command]` e
  `#[specta::specta]`, registrados no `specta_builder` em `src-tauri/src/lib.rs`.
- Nunca edite `src/bindings/tauri.ts` manualmente: o arquivo é gerado por `tauri-specta` e validado
  por testes em `src-tauri/src/lib.rs` e `src-tauri/src/ipc_smoke.rs`.
- O WebView opera sem permissões amplas de filesystem ou shell; toda operação em arquivos ou
  processos externos atravessa comandos tipados no backend Rust.

## Estrutura do Frontend (`src/`)

- `src/main.tsx` configura `QueryClientProvider` (`@tanstack/react-query`) e `src/router.tsx`
  declara as rotas via `@tanstack/react-router` com `createHashHistory`.
- `src/lib/ipc/` é a fronteira única do frontend com o IPC: encapsula chamadas de
  `src/bindings/tauri.ts` e dos plugins Tauri, valida retornos com `zod`, checa o runtime desktop
  (`isTauriRuntime()`) e normaliza erros de IPC para a UI. `src/lib/hooks/` guarda hooks e stores
  React (`use-*`, favoritos, exibição de cotas) e `src/lib/utils/` guarda utilitários puros
  (validação estruturada, segredos no editor, tema). Imports não-tipo de `src/bindings/` e `invoke`
  direto de `@tauri-apps/api/core` só são permitidos dentro de `src/lib/ipc/`.
- `src/features/*` organiza cada domínio de tela (`agents`, `ai-models`, `app-settings`,
  `claude-accounts`, `codex-accounts`, `coding-plans`, `configs`, `diff`, `environments`,
  `favorite-accounts`, `library`, `mcps`, `meta-accounts`, `openrouter-accounts`, `platon-accounts`,
  `projects`, `system-monitor`) atrás de barrel exports em `index.ts`. Importar arquivos internos de
  outra feature é proibido. (`library` suporta uma única fonte configurável Local ou SSH em
  `library-source.json`, mantendo `sync-state.json` e backups locais da máquina isolados no
  `data_dir()` XDG.)
- `src/components/` reúne componentes compartilhados em quatro pastas: `ui/` (primitivas shadcn,
  geradas pelo CLI), `patterns/` (composições como `PageShell`, `ActionToolbar` e `SectionCard`),
  `shell/` (barra de título, tema, bandeja, atualização, preferências e marca) e `widgets/`
  (`CodeEditor`, `AccountPlanBadge`, `FavoriteAccountButton`, `AgentCard`); os tokens semânticos
  ficam em `src/index.css`. Componentes React usam `PascalCase.tsx`, módulos sem JSX usam
  `kebab-case.ts` e diretórios usam kebab-case; `ui/` é isenta por ser gerada.

## Subsistema SSH Remoto

- O cadastro de ambientes persiste apenas metadados sob XDG via `crates/remote/src/ssh.rs`, sem
  alterar a configuração do OpenSSH do usuário.
- `SshTransport` executa o cliente `ssh` do sistema sem shell local e com flags não interativas
  estritas (`BatchMode=yes`, `StrictHostKeyChecking=yes`, `ForwardAgent=no`,
  `ClearAllForwardings=yes`, `PermitLocalCommand=no`).
- `crates/remote/src/remote_config.rs` restringe operações a um conjunto fechado de alvos e executa
  `remote_config.py` com entrada JSON. O script não mantém paths próprios: o Rust prefixa nele as
  linhas globais do manifesto (`MANIFEST_JSON`), e sem elas nenhum alvo é resolvido. Escritas da
  biblioteca e dos alvos de sincronização só ocorrem sobre o digest visto, substituem o arquivo
  atomicamente sem seguir links simbólicos e não são repetidas automaticamente em perda de
  confirmação.
- O editor remoto de arquivo único da
  [SPEC-0005](../specs/0005-editar-configuracoes-globais-de-agentes-via-ssh.md) foi removido
  (depreciado em 2026-12-23, nunca exposto na interface): não há sessões remotas abertas nem tokens
  de revisão no backend.

## Switcher de Contas e Cotas do Claude Desktop (Linux)

- `crates/claude-accounts` (`ClaudeDesktopSwitcher` em `switcher.rs`, `desktop.rs`, `snapshots.rs`,
  `process.rs`, `sessions.rs`, `spaces.rs`, `ssh_import.rs`, `source.rs`) opera sobre o diretório
  padrão `~/.config/Claude` (`ClaudeDesktopDir`), preservando a ordem das chaves em `config.json` e
  manipulando apenas as chaves de autenticação (`oauth:tokenCache`, `oauth:tokenCacheV2`,
  `lastKnownAccountUuid`) e os arquivos `Cookies` / `Cookies-journal`.
- Snapshots por conta (`accounts/<uuid>/`), até 10 backups rotacionados, `state.json`,
  `ssh-chats.json`, `spaces-seen.json` e `operation.lock` ficam no armazenamento XDG privado
  `claude-desktop-switcher` (`0o700`/`0o600`), protegido por `is_private_path` (inclusive contra
  symlinks) fora do editor, da biblioteca, da sincronização e dos backups.
- No Linux, `DesktopProcessController` (`process.rs`) controla `claude-desktop` via `/proc` (espera
  de commit de cookies, `SIGTERM` -> `SIGKILL` e relançamento desacoplado sem `unsafe` preservando
  `desktop_restart_command`), aplicando rollback automático em erros durante trocas ou sincronização
  de `claude-code-sessions`, `spaces.json` e chats via OpenSSH (`SshRunner`).
- A leitura de perfil e cotas (`/api/oauth/profile`, `/api/oauth/usage`) via `QuotaApiClient` e
  descriptografia local (`secret-tool`, `v10`/`v11`) ocorre sem fechar o Desktop, com backoff em
  HTTP 429 e marcação de conta desconectada em HTTP 401.
- `src-tauri/src/commands/claude_switcher.rs` expõe os comandos IPC tipados (`tauri-specta`) do
  switcher omitindo tokens, cookies, segredos descriptografados e stderr bruto do SSH, enquanto
  `src/features/claude-accounts/` implementa a interface unificada consumindo `src/lib/ipc/`.
- O provider Meta (Muse) vive em `src-tauri/src/meta_accounts.rs` (Linux): cadastro pay-as-you-go
  por API key (ambiente `META_`/`MODEL_` ou Secret Service `agents-manager-meta`, validado via
  `GET /v1/models`, sem barra de quota por falta de endpoint público de uso) e login OAuth
  device-code próprio contra `auth.meta.com`, cujas janelas de 5 horas/semanal vêm de
  `POST /muse-code/key` (endpoint sem contrato público, com cache de 5 minutos por conta).

## Saída HTTP e proxy

- Chamadas com credencial de conta (login, renovação de token e cota de Claude, Meta, OpenRouter e
  Platon) usam conexão **direta**: `.no_proxy()`, sem redirects e sem retry, em
  `src-tauri/src/provider_http.rs` e `crates/claude-accounts/src/source.rs`. Um proxy vindo do
  ambiente nunca entra no caminho do token. Provider novo usa `ProviderHttp`.
- Exceção: o catálogo de modelos (`src-tauri/src/commands/ai_models.rs`, chave da Artificial
  Analysis) segue o proxy do sistema. Não é credencial de conta, há quem só alcance a rede por proxy
  corporativo, e sobre HTTPS o proxy apenas encaminha os bytes cifrados.

## Guardrails de Qualidade e Arquitetura

- `scripts/docs-check`: valida `AGENTS.md` (metadados CASA, DoD global, ponteiros em `Context map` e
  limite de 150 linhas), frontmatter, grafo causal, imutabilidade de ADRs aceitas e índices gerados
  (`docs/index.json`, `docs/adr/README.md`, `docs/specs/README.md`).
- `scripts/ci/validate.ts`: executa `guards`, `fast` e `local`. Os quatorze guardrails em
  `scripts/guards/` cobrem: `check-feature-boundaries.ts` (sem imports profundos/cruzados entre
  `src/features/*`, sem imports de `src/features/` em `src/components/`, `src/hooks/` e `src/lib/`
  (o app compõe o conteúdo), sem imports não-tipo de `src/bindings/` nem `@tauri-apps/api/core` fora
  de `src/lib/ipc/`), `check-naming-conventions.ts` (`PascalCase.tsx` para componentes,
  `kebab-case.ts` para módulos e kebab-case para diretórios em `src/components/` exceto `ui/`,
  `src/features/` e `src/lib/`), `check-component-size.ts` (máximo de 250 linhas em `.tsx` de
  `src/components/` e `src/features/`, exceto `ui/`, testes e stories), `check-style-drift.ts` (sem
  `style={{...}}`, classes arbitrárias Tailwind ou `<button>` nativo em `src/features/`,
  `src/components/patterns/`, componentes em `src/components/shell/` e `src/components/widgets/` e
  `src/router.tsx`), `check-capabilities.ts` (allowlist das permissões Tauri concedidas e uma janela
  por arquivo de capability), `check-i18n-conventions.ts` (copy visível fora dos catálogos, chaves
  `t(...)` ausentes em `en` e divergência entre `en` e `pt-BR`, SPEC-0020), `check-raw-colors.ts`
  (bloqueia paleta crua do Tailwind, hexadecimais e funções de cor CSS fora de allowlists),
  `check-css-var-usage.ts` (bloqueia `var(--...)`, sintaxe `-(...)` e propriedades customizadas
  inline fora do design system), `check-css-files.ts` (garante `src/index.css` como stylesheet única
  e proíbe `<style>` fora de `src/components/ui/`), `check-ui-conventions.ts` (Copy Budget de até
  110 caracteres em `description` de `<PageShell>` e bloqueio de `max-w-*` em `<PageShell>` ou
  overrides `h-10`/`h-11`/`h-12` em `<Button>` nas telas baseadas em `PageShell`),
  `check-story-coverage.ts` (exige `.stories.tsx` irmã em componentes compartilhados),
  `check-tanstack-conventions.ts` (bloqueia APIs depreciadas de Query e exige `tableFeatures(...)`
  no topo do módulo) e `check-design-system.ts` (máximo de 180 linhas, tokens obrigatórios, paridade
  `:root`/`.dark`, integridade de `@theme inline` e zero cores literais fora dos blocos de tema em
  `src/index.css`).
- `check-rust-file-size.ts` limita arquivos `.rs` de `crates/` e `src-tauri/src/` (exceto `tests/`)
  a 600 linhas; arquivos legados ficam em `RUST_SIZE_BASELINE` como teto que só pode diminuir (nunca
  adicione entradas). Os guards compartilham `scripts/guards/lib.ts` (`ROOT`, `walkFiles`,
  `countLines`, `stripCommentsPreservingLines`); reutilize-o em vez de reimplementar.
  `bun run validate` também roda ShellCheck, `cargo deny` e `cargo machete` (paridade com o CI;
  ignorados com aviso se a ferramenta não estiver instalada) e o `tsconfig.json` usa
  `noUncheckedIndexedAccess`.
- `scripts/` se divide em `guards/` (guardrails), `ci/` (`validate.ts` e os hooks `pre-commit` e
  `pre-push` invocados pelo Husky), `release/` (`compute-release.ts` para SemVer,
  `updater-pubkey.ts` para a chave pública do updater, `resolve-release.sh` e `release-assets.ts` no
  workflow de release, cujo job `sign` é o único que assina pacotes e não executa código de build) e
  `tools/` (`generate-ui-catalog.ts`); na raiz ficam as ferramentas CASA (`docs-check`,
  `docs-reserve`, `casa-update-check`), `install-smoke.sh` e `claude-hooks/`. Saídas geradas (build
  do Vite, Storybook, coverage e Playwright) vão para `.artifacts/`, ignorada pelo git, e
  `src-tauri/tauri.conf.json` aponta `frontendDist` para `.artifacts/dist`.
- `bun run check` complementa os guardrails com Biome (`biome.json`: máximo de 400 linhas fora de
  testes e `noConsole`), `tsc --noEmit`, `cargo fmt --all -- --check` e `cargo clippy`.
