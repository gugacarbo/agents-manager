# Grupo 5 — Coding Plans

**Base:** `b4faae9` (v0.10.1). **Status: completo** — 5A–5F concluídas. Nenhuma conta real foi
exercitada (sem credenciais; sondagens apenas com homes temporários).

## 5A — Comportamento compartilhado

Validação: Vitest do escopo (20 verdes); `check:guards` exit 0. Sem runtime com contas reais.

### MEDIUM — Visão "Favorites" (inicial) mostra títulos vazios p/ favoritos órfãos/filtrados

- `CodingPlansPage.tsx:55-62,160-164`; `favorite-accounts.ts` nunca poda favoritos de contas
  excluídas/desconectadas; seções mostram título sem cartões nem `EmptyState` (OpenRouter diverge,
  retorna `null`). Correção: podar chaves sem conta ao montar seções + `EmptyState` quando
  `favoritesOnly && visible == 0`.

### MEDIUM — "Refresh quotas" desabilitado na visão padrão; sem recuperação de erro em overview

- `CodingPlansPage.tsx:74-75,107` (early-return em favorites = visão inicial) contraria SPEC-0016
  caso 6; refresh global pula Claude sem estado (`:76`) e retries de grupo são suprimidos em
  overview p/ Claude/Codex (Meta/Platon mantêm). Falha de carga do Claude na visão geral não tem
  caminho de recuperação além de trocar o filtro. Correção: remover early-return, chamar `retry()`
  do Claude quando `!state`, liberar retry em overview.

### MEDIUM — Erro de query nas favoritas zera sidebar/bandeja sem mensagem

- `use-favorite-tray-accounts.ts:97-126` (sem `isError`); bandeja mostra título + lista vazia,
  sidebar some (`FavoriteSidebarAccounts.tsx:59-64`), queries com `retry: false`. Três estados
  diferentes p/ a mesma conta. Correção: propagar `isError` e texto de indisponibilidade nas três
  superfícies.

### MEDIUM — Sidebar de favoritas incompleta e sem status da conta

- `FavoriteSidebarAccounts.tsx:67` só itera `codex|platon` (Meta/OpenRouter invisíveis, embora a
  bandeja os mostre); `favoriteSidebarEntries` descarta `status`/`error` e o gauge depende 100% de
  `quotaIcon` do backend vir `offline`. Correção: incluir status/`hasProblem` (mesma regra da
  bandeja) e decidir explicitamente exibir ou não Meta/OpenRouter.

### LOW — Cota indisponível vira 0% na barra da bandeja

- `TrayQuotaWindows.tsx:27-34` (`value ?? 0`, `aria-valuenow=0`) embora texto mostre "N/A" — viola
  SPEC-0015 caso 4. Correção: não montar `Progress` quando valor é `null`.

### LOW — Textos hardcoded em inglês ignoram idioma; provedores ocultos seguem consultando

- Literais em filtros/seletor/sidebar/bandeja (`CodingPlansPage.tsx:36-44,134,233`;
  `favorite-tray-accounts-utils.ts:32-37`) apesar de chaves `codingPlans.*` existirem nos dois
  catálogos. E só OpenRouter recebe `enabled=visible(...)` — demais hooks consultam mesmo
  ocultos/filtrados. Correções: `t(...)` nos literais; `enabled` nos hooks montados só pela página.

Lacunas: nenhum teste p/ `FavoriteSidebarAccounts`, `favoritesOnly`, favorito órfão, refresh em
Favorites, erro de query em tray/sidebar (cleanup do teste usa chave errada,
`CodingPlansPage.test.tsx:126`); drift documental — SPEC-0015/0016 `accepted` com
`implemented-by: []` tratam só Claude/Codex e abrem em "All providers", implementação tem 5
provedores e abre em "Favorites". Conformes: links legados `/accounts/claude|codex`; falha de um
provedor não bloquea os demais; bandeja trata `loginRequired` coerentemente quando a query retorna
dados; preferência de cotas é fonte única (`displayQuota`).

## 5B — Claude (troca de conta, rollback, permissões, segredos)

Validação: `cargo test -p agents-manager-claude-accounts` (39 verdes); testes IPC do switcher (4
verdes); Vitest do DoD da SPEC-0011 (11 verdes). Segredos fora de IPC/logs confirmado (DTOs sem
token/cookie, `stderr` nulo, `0o600`/`0o700`, `is_private_path` com symlink). **1 HIGH.**

### HIGH — Rollback silencioso e parcial: falha ao restaurar é engolida

- `switcher.rs:665-669,734-738,931-935`
  (`let _ = restore_backup(...); let _ = restart_desktop(...)`). Se o restore falha no meio (disco
  cheio em `Cookies`), o erro original é retornado como se o rollback tivesse funcionado; backup
  cobre só `config.json`+cookies (`snapshots.rs:90-97`) e restaura arquivo a arquivo sem atomicidade
  conjunta — pode ficar conta A no config com cookies da B. Mutações laterais (`sync_sessions`
  copiados, `spaces.json`/`spaces-seen.json`, chats movidos) **não são desfeitas**. Viola SPEC-0011
  caso 4.
- Menor correção: propagar resultado do restore (erro distinto/`StorageUnavailable`) tentando
  relaunch mesmo assim; registrar arquivos de sessions p/ remoção, ou aceitar explicitamente no
  contrato que sessions/spaces não voltam.

### MEDIUM-ALTA — Erros de spaces/SSH nunca disparam rollback

- `switcher.rs:590-595,599-625` (`let _ = sync_spaces/import_ssh/tidy`). SPEC-0011 exige rollback em
  erro de sincronização; só `sync_sessions` propaga. IPC retorna sucesso com spaces/chats
  possivelmente ausentes. Correção: propagar `io::Result` p/ a closure de mutação ou estado de
  sucesso parcial explícito.

### MEDIUM — Espera de commit de cookies furada nos caminhos reais

- `switcher.rs:346-357,372-392,540`; poll principal `refreshAllClaudeSwitcherQuotas`
  (`use-claude-accounts.ts:43`) nunca chama `notice_sign_in`; 1ª leitura tem `looked=false` ⇒ login
  recente invisível e `quit()`+cópia de `Cookies` antes do flush do Chromium (até 30s).
  Auto-discover salva snapshot com Desktop rodando, copiando `Cookies`/`-journal` sem quiescência.
  Correção: `notice_sign_in` também em `refresh_quotas_inner` + inicializar `signed_in_at` por
  `mtime` recente dos cookies.

### MEDIUM — Falha pós-mutação (persistir estado/relançar) reportada como falha total

- `switcher.rs:671,740-745,937`. Troca já efetivada em `~/.config/Claude`,
  `save_state`/`restart_desktop` falha ⇒ erro total com Desktop fechado, sem rollback/retry; UI pode
  repetir a ação sem entender o estado. Correção: nova tentativa via `app_exe` persistido;
  persistindo, retornar estado atualizado (sucesso com Desktop fechado).

### MEDIUM-BAIXA — Desktop reaberto externamente entre `quit()` e mutação não é detectado (TOCTOU)

- `switcher.rs:710-732`; `process.rs:295-308`. `operation.lock` serializa só o app; nada recheca
  `is_running()` antes da mutação — Electron pode regravar por cima. Viola ADR-0013. Correção:
  rechecar antes da closure; se voltou, encerrar de novo ou abortar com rollback.

### LOW — `create_private_dir_all` não endurece diretórios pré-existentes; `remove_account` apaga snapshot antes de persistir estado

- `desktop.rs:415-424` (`mode(0o700)` só vale p/ diretórios criados — verificado empiricamente);
  `switcher.rs:971-977` (falha de `save_state` deixa `state.json` apontando conta sem snapshot).
  Correções: `set_permissions(0o700)` em diretório existente; salvar estado antes de remover o
  diretório.

Lacunas: sem Desktop real/credenciais (Achados 3 e 5 por leitura); nenhum teste injeta falha no meio
do rollback nem em `sync_spaces`/SSH — por isso 1–2 passam invisíveis.

## 5C — Codex

Validação: `cargo test codex_accounts` (10 verdes); Vitest (9 verdes); sondagem real do protocolo
com `codex` 0.160.1 e `CODEX_HOME` temporário vazio (sem login). Conformes: isolamento por perfil
(`CODEX_HOME` por conta, spawn sem shell, env de API keys removido), `0o700`/`0o600`, raiz privada
bloqueada inclusive via symlink, URL allowlist `auth.openai.com`, reconexão com mismatch preserva
sessão, falha parcial marca `stale`, cooldown 60s pós-429.

### MEDIUM-ALTA — Login síncrono na main thread e sob o mutex global durante RPCs longos

- `commands/codex_accounts.rs:20,30` (handlers síncronos, ao contrário dos refreshes async);
  `codex_accounts.rs:760-763,819,856-859` (lock mantido por `complete_login` inteiro, incl. 2 RPCs
  de até 30s e `retire_profile` com novo spawn/`remove_dir_all`). UI chama `complete` a cada 1s ⇒
  congela janela/tray por segundos até ~2min; `cancel/start/refresh` bloqueados atrás do mutex.
  Correção: async + `spawn_blocking`, soltar guard após remover a tentativa, `retire_profile` fora
  do lock.

### MEDIUM — Abertura da tela espera refresh completo de todas as contas, sem mostrar snapshot persistido

- `use-codex-accounts.ts:55-61` (`queryFn = refreshAll…`), `codex_accounts.rs:1048-1056`
  (sequencial, spawn por conta). Backend tem leitura instantânea via `list()` (usada pela bandeja),
  nunca usada como fonte inicial ⇒ spinner por dezenas de segundos mesmo com snapshot válido em
  disco (contraria SPEC-0013). Correção: `queryFn` com cachedisk + refresh em background.

### MEDIUM — Erro "authentication required" do `rateLimits/read` classificado como rate-limit

- `codex_accounts.rs:214-218` (substring `"rate limit"`), `:392-396`, `:1013-1017`. Sondagem real:
  erro `-32600` `"codex account authentication required to read rate limits"` contém a substring ⇒
  mensagem errada, cooldown indevido, cartão sem ação Reconectar (só `loginRequired` oferece,
  `CodexAccountCard.tsx:158`). Correção: tratar frases de autenticação antes do substring;
  idealmente enum de erro interno.

### MEDIUM — Readicionar a mesma conta ChatGPT cria cadastro duplicado

- `codex_accounts.rs:862-903` (ramo de cadastro faz `push` sem comparar identidade — reconexão
  compara). Duas entradas idênticas, perfis/sessões independentes, refresh duplicado. Correção: se
  `compare_identity == Match` em algum registro, falhar ou reutilizar.

### LOW-MEDIA/LOW — Canal descarta notificações; reconexão pode apagar identidade salva; `usedPercent` fracionário descartado

- `codex_accounts.rs:200-226` (timeout reiniciado por mensagem, sem bound total), `:247-268`
  (`wait_notification` consome no máximo 1 mensagem — notificação espontânea à frente de
  `account/login/completed` pode ser perdida, login pendurado até 600s); `:831,842-852` (identidade
  sobrescrita antes do resultado de cotas, erro engolido preserva candidato vazio); `:644-651`
  (`as_i64` descarta `12.5`). Correções: drenar até orçamento total + deadline total; mesclar só
  campos `Some` (padrão do refresh); aceitar `f64` com clamp. (Fatia de payload real não confirmada
  — fixtures usam inteiros.)

## 5D — Meta

Validação: `cargo test meta_accounts` (5 verdes); Vitest (25 verdes); `tray_accounts` (4 verdes).
Conformes: hosts fixos, `redirect::none`, `retry::never`, teto 1 MiB, allowlist estrita de URL
(`auth.meta.com:443` sem userinfo, com teste), segredos nunca cruzam IPC, registry `0700`/`0600`
atômico, PAYG honesto sem barra inventada, janela ausente ≠ 0%.

### MEDIUM-ALTA — Cache de 5 min do OAuth convertido em erro; erro cacheado pode sobreviver ao sucesso

- `meta_accounts.rs:866-876` (hit de cache → `fail()`), `:824-848` (marca `stale`+`error`),
  `:882-891` (sucesso **não** limpa `last_key_error`). Auto-refresh a cada 3 min ⇒ 2º tick cai no
  cache e pisca o cartão p/ erro ("Meta usage was refreshed recently." tratado como falha); erro
  antigo reutilizado mesmo após sucesso intermediário. Viola SPEC-0018:40-41. Correção: hit de cache
  com última chamada OK retorna `Ok` atual; limpar `last_key_error` no sucesso.

### MEDIUM — `loginRequired` efêmero, por substring, e ignorado pela bandeja

- `meta_accounts.rs:835-837` (`contains("rejected") || contains("sign-in")`); persistência só no
  sucesso. 401 devolve `loginRequired` só no retorno de `fail()`; registro continua `Ready` —
  bandeja (via `list_accounts`, `commands/meta_accounts.rs:58`) e refetch mostram `Ready`. API key
  rejeitada e 429 do mint (contém "sign-in") também viram `loginRequired`. Bandeja ignora
  `status`/`stale`/`error` (`tray_accounts.rs:491-535`). Correção: persistir status em
  `fail()`/sessão lida por `view_account`, classificar por tipo/código HTTP, bandeja rebaixar p/
  offline.

### MEDIUM — Token OAuth sem expiração/refresh nem caminho de re-login no cartão

- `meta_accounts.rs:482-510` (ignora `expires_in`/`refresh_token`), `:1069-1092` (descarta API key
  mintada, grava `access_token` como permanente); cartão só tem Refresh/Remove. Token
  expirado/revogado ⇒ 401 permanente sem ação de refazer device-code na UI. Correção: capturar
  expiração/refresh se emitidos; ação "Sign in again" quando `loginRequired`.

### MEDIUM-BAIXA — 401/429 inconsistente entre os três endpoints; sem dedupe de cadastro

- `meta_accounts.rs:441-451` (429 do `validate_api_key` genérico, sem `Retry-After` nem cache —
  refresh manual repetido bate sem limite), `:521-523` (429 do mint explícito e cacheado),
  `:483,506-508` (poll ignora status HTTP: erro OAuth desconhecido vira falha terminal). Cadastro
  (`:763`, `:1093`) não deduplica mesma env var/segredo/e-mail ⇒ N cópias com caches próprios
  multiplicam chamadas ao endpoint com rate-limit. Correções: mapear 429 uniformemente (respeitar
  `Retry-After`, tratar 429/5xx no poll como `Pending`+`slow_down`), cache/coalescência no PAYG,
  reutilizar registro existente no cadastro.

### BAIXA-MÉDIA/LOW — Percentuais sem clamp; corrida de cancelamento do device-code; chave sem trim aceita qualquer 2xx; remoção apaga segredo antes de gravar registry

- `meta_accounts.rs:219-269` (sem clamp 0–100, `resets_at` em ms vira `None` silencioso, janela sem
  percentual descartada); `:997-1046` + `use-meta-accounts.ts:205-212` (cancel não aguarda poll em
  voo — conclusão tardia pode criar conta cancelada; tentativas abandonadas acumulam);
  `:738-741,381,439-451` (sem trim, valida 2xx sem shape); `:962-966` (ordem
  remove-segredo→grava-registry inverte a dos cadastros). Correções pontuais em cada ponto.

Lacunas: API real nunca exercitada (TTL/`refresh_token`, shape de `/v1/models`, efeito de mintar key
por refresh — se rotaciona no servidor, refresh automático rotacionaria a chave da CLI externa); sem
testes de integração Rust p/ refresh/cache/401/429 (fake de `MetaApi` existe mas nunca instanciado).

## 5E — OpenRouter

Validação: `cargo test openrouter_accounts` (13 verdes); Vitest focados (4 verdes). Conformes:
origem fixa, `no_proxy`, sem redirects/retry, PKCE S256 + `state` no callback local, segredo só no
Secret Service/Keychain, registry `0600`/`0700` atômico.

### MEDIUM — Erro de autenticação não persiste; conta rejeitada volta a parecer saudável após reiniciar

- `openrouter_accounts.rs:70-79` (sem campo de erro/última tentativa), `:839-848` (erro só no cache
  em memória), `:615` (`view_account` só lê erro da sessão). Chave revogada ⇒ restart retorna
  `error=None` com usage antigo, `stale=false`, favorito "Ready" até próximo refresh. Correção:
  persistir `last_error`+`last_attempt_at`, limpar no sucesso; teste simulando restart.

### MEDIUM — Bandeja nativa ignora `account.error`

- `tray_accounts.rs:562-602` monta snapshot de `usage`/`limit` sem consultar `error` — página mostra
  alerta+stale, bandeja mostra % como ativo. Correção: `error.is_some()` ⇒ snapshot `Offline` (ou
  stale); teste unitário.

### MEDIUM — Lock global do registry mantido durante rede e Secret Service

- `openrouter_accounts.rs:810-816` (lock antes de `secrets.lookup` 10s + `fetch_key` 25s), disputado
  por `list_accounts`/`register_key`/`remove_with`; front com `refreshAll` sequencial
  (`openrouter-accounts-api.ts:90-96`) e `busy` único. Correção: credencial+snapshot fora do lock
  (padrão já usado em `add_account`), reacquirir só p/ gravar revalidando existência. (Mesmo padrão
  de 5F-F1.)

### BAIXA-MÉDIA/LOW — Cancelamento de OAuth não é terminal; 1ª conexão TCP inválida encerra o fluxo; whitespace interno aceito

- `openrouter_accounts.rs:355-361,727-740` (corrida pós-`check`: cancel após validação ainda
  adiciona a conta; chave cunhada pode ficar órfã); `:410-411,296-316` (`wait_for_code` aceita 1
  conexão — scan local/`favicon` aborta fluxo de 600s; `state` protege contra injeção); `:628-633`
  (espaços/tab internos passam ao bearer). Correções: rechecar geração antes de `secrets.store`;
  responder 400 e continuar escutando; trim + rejeitar whitespace/controle.

## 5F — Platon

Validação: `cargo test platon` (12 verdes); Vitest (24 verdes); e2e mockado (1 verde). Conformes:
segredo nunca sai do backend, host fixo/`no_proxy`/sem redirect-retry, ordem do ADR-0018 (valida
antes de gravar cofre, compensa falhas nos dois sentidos), gate de inferência só com catálogo fresco
a preço zero confirmado, namespace de env revalidado a cada uso.

### MEDIUM — Lock global do registry mantido durante rede e cofre (bloqueia todas as contas)

- `platon_accounts.rs:655,678-679,737,751-752,805,808-810` — `_guard` antes de lookup (10s) +
  `fetch_usage` (15s) ou teste de taxa (3 chamadas ≈45s); `list_accounts` disputa o mesmo mutex.
  Correção: resolver credencial sob lock, liberar p/ rede, reacquirir p/ persistir revalidando
  existência. (Mesmo padrão de 5E.)

### MEDIUM — Contrato `pools.modo`: Rust emite string livre, Zod exige literal `"pools"` e derruba a lista inteira

- `platon_accounts.rs:224` vs `platon-accounts.ts:34` (+ bindings `modo: string`). `modo != "pools"`
  reproduzido ⇒ parse falha, seção inteira num erro genérico. Correção: `z.string()` no TS ou
  normalizar desconhecidos no Rust.

### MEDIUM — Teste de rate limit ignora flags do snapshot e anuncia sucesso sem inferência

- `PlatonRateLimitsPanel.tsx:89-117`; `use-platon-accounts.ts:157-159` (toast incondicional);
  backend monta flags em `platon_accounts.rs:410-426`. `inferenceAttempted:false`/headers ausentes ⇒
  UI mostra "Unavailable" + toast de sucesso sem motivo. Correção: derivar aviso dos flags; toast só
  com inferência tentada.

### MEDIUM-BAIXA — Freshness claim em tentativa falha suprime retry por 60s; `pools` vazio sombreia `windows` válidas

- `quota_freshness.rs:45-62` grava claim antes da busca; ramo de erro (`platon_accounts.rs:776-794`)
  não invalida ⇒ refresh global nos 60s seguintes é no-op silencioso (SPEC-0017 caso 4 parcial).
  `platon_accounts.rs:220-235`: `pools` vira `Some` mesmo vazio e sombreia `windows` nos três
  consumidores (cartão, resumo, ícone offline). Correções: `invalidate` no erro (ou `force=true`
  manual); descartar `pools` vazio no parser.

### LOW — Valores sem faixas; credencial sem normalização; conta `blocked` continua `Ready`

- `usage_parse.rs:7-13` (sem clamp 0–100 nem rejeição de dinheiro negativo);
  `platon_accounts.rs:671-675` + `shell_env.rs:58-63` (chave com espaços persiste; env só-espaços
  aceita); `platon_accounts.rs:692,756` (status ignora `blocked`). Correções: clampar no parser,
  `trim()`/rejeitar whitespace, `Unavailable` quando `blocked`.

Lacunas (gerais do grupo 5): sem credenciais/serviços reais em nenhuma trilha; persistência de erro
pós-restart e coerência página×sidebar×bandeja dependem de código, não de runtime;
SPEC-0015/0016/0017 e SPEC-0013 seguem `implemented-by: []` apesar de implementadas (drift
documental).

## Integração do grupo

Cenário "conta favorita perde autenticação ⇒ página, sidebar e bandeja coerentes" **não se
sustenta** hoje, por causas distintas por provedor, todas confirmadas por leitura (+ sondagem de
protocolo no Codex): página mostra status, mas sidebar ignora Meta/OpenRouter e descarta
`status`/`error` (5A), bandeja web zera em erro de query (5A) e a bandeja nativa ignora
`error`/`stale`/`loginRequired` (Meta 5D, OpenRouter 5E, Platon `blocked` 5F), e o erro de
autenticação é efêmero em Meta (`loginRequired` não persiste) e OpenRouter (só em memória). Causa
raiz compartilhada: **estado de erro de conta não é persistido nem propagado uniformemente** — cada
provedor inventou o seu (sessão, substring, cache). Padrões estruturais repetidos: lock de registry
durante rede/cofre (OpenRouter, Platon; main-thread no login Codex), classificação de erro por
substring em inglês (Codex, Meta), cadastro sem dedupe (Codex, Meta) e percentuais sem clamp (Meta,
Platon; Codex fracionário). Recomendação de consolidação: um contrato único de estado por conta
(status persistido + erro + última tentativa, lidos igual por página/sidebar/bandeja), antes de
correções pontuais por provedor.
