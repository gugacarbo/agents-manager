---
status: accepted
date: 2026-12-01
builds-on: [ADR-0013]
# prettier-ignore
implemented-by: [crates/claude-accounts/src/lib.rs, crates/claude-accounts/src/switcher.rs, crates/claude-accounts/src/snapshots.rs, crates/claude-accounts/src/source.rs, crates/claude-accounts/src/desktop.rs, crates/claude-accounts/src/sessions.rs, crates/claude-accounts/src/spaces.rs, crates/claude-accounts/src/ssh_import.rs, src-tauri/src/commands/claude_switcher.rs, src/lib/ipc/claude-accounts.ts, src/features/claude-accounts/ClaudeAccountsSection.tsx]
---

# Alternar contas, monitorar cotas e importar sessões do Claude Desktop no diretório padrão

## Goal

Permitir que o usuário gerencie múltiplas contas do Claude Desktop no Linux a partir do diretório
padrão (`~/.config/Claude`), descobrindo a conta ativa, adicionando novas contas, alternando entre
contas salvas, monitorando cotas sem fechar o Desktop e sincronizando sessões locais, spaces e chats
via SSH.

## Flow

1. Ao abrir a tela de contas, o sistema consulta `get_state`: lê a conta ativa em
   `~/.config/Claude/config.json` e, se for desconhecida em `state.json`, obtém perfil e uso via
   OAuth, salva o snapshot inicial e exibe a lista de contas com uso das janelas de 5h e 7d.
2. Para adicionar outra conta (`add_account`), o usuário inicia o fluxo: o backend aguarda o commit
   de cookies se o login atual for recente, encerra o Claude Desktop, grava um backup rotacionado,
   salva o snapshot da conta ativa, limpa apenas as chaves de autenticação e os cookies locais e
   relança o Desktop na tela de login. Após o usuário autenticar no Desktop, o próximo `get_state`
   descobre e registra a nova conta.
3. Para alternar de conta (`switch_account`), o backend opcionalmente consulta chats SSH se o
   recurso estiver ativo, aguarda o commit de cookies, encerra o Desktop, cria um backup
   rotacionado, salva o snapshot da conta atual e restaura o snapshot da conta de destino sob o
   diário de troca (única etapa obrigatória, com rollback em erro). Com o diário limpo e o Desktop
   ainda fechado, sincroniza `claude-code-sessions`, `spaces.json` e chats SSH em regime de melhor
   esforço, relança o Desktop, atualiza a conta ativa e a cota e informa o que não foi sincronizado.
4. Para atualizar cotas (`refresh_quotas`), o backend lê e descriptografa `oauth:tokenCacheV2` do
   `config.json` ativo ou do snapshot `accounts/<uuid>/config.json` sem fechar o Desktop, mantendo
   backoff em HTTP 429 e marcando `problem` em HTTP 401.
5. O usuário pode habilitar/desabilitar a importação SSH (`set_ssh_import`), disparar sincronização
   manual de chats (`import_chats`) ou remover uma conta inativa (`remove_account`).

## Contract

- Todas as mutações em snapshots e em `~/.config/Claude` são serializadas via `operation.lock` e
  executadas com o Claude Desktop encerrado (`SIGTERM` -> `SIGKILL`, preservando flags de
  `desktop_restart_command` no relançamento desacoplado sem `unsafe`).
- Snapshots e backups residem sob armazenamento XDG privado (`claude-desktop-switcher`, diretórios
  `0o700`, arquivos `0o600`), retendo até 10 backups rotacionados; `is_private_path` bloqueia o
  acesso a esses caminhos pelo editor, biblioteca, sincronização e backups de configuração.
- A escrita em `config.json` preserva a ordem das chaves e todas as entradas fora de
  `["oauth:tokenCache", "oauth:tokenCacheV2", "lastKnownAccountUuid"]`.
- Nenhuma resposta IPC (`SwitcherStateView`, `SwitcherAccount`, `AccountUsage`, `SwitcherError`) ou
  registro de log expõe tokens OAuth, cookies, segredos descriptografados ou saída bruta de SSH.
- A sincronização de sessões e spaces preserva entradas `deleted_*`, `cliSessionId` e compara
  `lastActivityAt`/mtime; remove chaves `projects` e `migration` em `spaces.json`, rastreia
  exclusões em `spaces-seen.json`, arquiva chats SSH substituídos em `superseded-chats/` e limpa
  chats arquivados.
- Só o login é transacional. Chats, `spaces.json`, `spaces-seen.json`, `archived-sessions.idx` e a
  importação SSH são melhor esforço: nunca bloqueiam nem desfazem a troca, um arquivo corrompido ou
  ilegível nunca é sobrescrito nem esvaziado, e chats só são movidos depois de o diário ser limpo,
  com o Desktop fechado. Um chat que não puder ser movido permanece na origem.
- `SwitcherStateView` informa o desfecho parcial em `syncIssues` (lista de `{ code, path }`, com
  `code` em `chats`, `projects`, `archivedIndex`, `sshChats`, `sshHost`, `chatCleanup` ou
  `desktopOpen`; em `sshHost`, `path` é o nome do host), `relaunchFailed` e `persistFailed`. A
  interface traduz os códigos, mostra o caminho e mantém o aviso até a próxima ação; em
  `import_chats`, o que ficou de fora é apresentado como erro.

## Edge cases

| #   | WHEN                                                                                                                                                                       | THE SYSTEM SHALL                                                                                                                                                                                                                         |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | `get_state` encontra uma conta autenticada em `~/.config/Claude/config.json` ausente de `state.json`                                                                       | Consultar `/api/oauth/profile`, salvar o snapshot inicial (`config.json` e cookies) em armazenamento privado (`0o700`/`0o600`), buscar o uso inicial e exibi-la como conta ativa.                                                        |
| 2   | O usuário aciona `add_account` logo após um login recente no Desktop                                                                                                       | Aguardar a janela de commit de cookies do Chromium (`Cookies` mtime > `signed_in_at` ou 30s + 5s), encerrar o Desktop, fazer backup, salvar a conta ativa, limpar o login local e relançar.                                              |
| 3   | O usuário aciona `switch_account` para outra conta salva                                                                                                                   | Encerrar o Desktop, fazer backup rotacionado (máximo 10), salvar a conta atual, restaurar o snapshot alvo, limpar o diário, sincronizar `claude-code-sessions`, `spaces.json` e chats SSH com o Desktop fechado, e relançar.             |
| 4   | Ocorre erro na etapa de credenciais de `switch_account` ou `add_account` (salvar a conta atual, restaurar ou limpar o login, limpar o diário)                              | Executar rollback imediato a partir do backup recém-criado, preservar a conta ativa anterior sem corromper `~/.config/Claude`, não copiar nem mover chat algum e retornar erro estruturado (`SwitcherError`).                            |
| 5   | O usuário aciona `refresh_quotas` com o Claude Desktop em execução                                                                                                         | Ler `oauth:tokenCacheV2` do `config.json` ativo ou de `accounts/<uuid>/config.json` sem fechar o Desktop, descriptografar via `secret-tool` (`v10`/`v11`) e atualizar janelas de 5h e 7d.                                                |
| 6   | A API OAuth retorna HTTP 429 ou HTTP 401 durante consulta de perfil ou cota                                                                                                | Em HTTP 429, aplicar backoff exponencial por conta preservando dados em cache; em HTTP 401, registrar `problem` de conta desconectada sem apagar o snapshot nem interromper outras contas.                                               |
| 7   | A importação SSH está habilitada e um host conhecido está inacessível ou excede `ConnectTimeout=10`                                                                        | Executar `ssh` não interativo com flags restritas, preservar os chats em cache de `ssh-chats.json` para o host inacessível e continuar com os demais hosts disponíveis, informando cada host inacessível em `syncIssues` como `sshHost`. |
| 8   | O usuário aciona `import_chats` quando há chats SSH substituídos ou arquivados                                                                                             | Atualizar descoberta SSH se habilitada, encerrar o Desktop, fazer backup, salvar a conta ativa, sincronizar, mover chats substituídos para `superseded-chats/`, limpar arquivados e relançar o Desktop.                                  |
| 9   | O usuário aciona `remove_account` para a conta ativa ou para uma conta inativa                                                                                             | Rejeitar a remoção da conta atualmente ativa com erro estruturado; para conta inativa, excluir `accounts/<uuid>/` e remover o registro de `state.json`.                                                                                  |
| 10  | Qualquer fluxo tenta acessar snapshots por caminho direto, symlink ou inspecionar erros/IPC                                                                                | Bloquear o caminho via `is_private_path` (incluindo canonicalização de symlinks) e omitir tokens, cookies, chaves descriptografadas e stderr bruto do SSH de DTOs e logs.                                                                |
| 11  | `spaces.json`, `spaces-seen.json`, `archived-sessions.idx`, um índice de chat, `ssh-chats.json` ou `ssh_configs.json` está corrompido ou ilegível durante `switch_account` | Concluir a troca, deixar o arquivo intacto, sincronizar o restante e informar o código e o caminho em `syncIssues`. Destino `spaces.json` ou `spaces-seen.json` ilegível suspende apenas a mesclagem de projetos.                        |
| 12  | A mesma condição, ou uma falha de escrita, ocorre em `import_chats`                                                                                                        | Sincronizar o restante e apresentar um erro com o código e o caminho de cada arquivo, sem rollback.                                                                                                                                      |
| 13  | Mover um chat substituído falha no meio da limpeza                                                                                                                         | Manter o chat na origem, continuar com os demais e informar o caminho como `chatCleanup`.                                                                                                                                                |
| 14  | O Desktop é reaberto após o commit do login e não pode ser encerrado                                                                                                       | Não sincronizar nada e informar `desktopOpen`, mantendo a troca. Se for reaberto durante a sincronização, parar antes da próxima etapa de escrita, sem encerrá-lo, e informar o mesmo código.                                            |
| 15  | O relançamento do Desktop falha após `add_account`, `switch_account` ou `import_chats`                                                                                     | Manter a ação concluída e informar `relaunchFailed` na interface.                                                                                                                                                                        |
| 16  | A troca é efetivada mas `state.json` não pode ser salvo                                                                                                                    | Manter a troca e informar `persistFailed` na interface.                                                                                                                                                                                  |

## Open questions

Nenhuma questão em aberto.

## Definition of Done

```bash
cargo test -p agents-manager-claude-accounts                             # exit 0 — casos 1–16: snapshots, sessões, spaces, SSH import, switcher, sincronização parcial e is_private_path
cargo test -p agents-manager --lib                                       # exit 0 — comandos IPC e estado do switcher no backend Tauri
bun run test:ts src/features/claude-accounts/ClaudeAccountsPage.test.tsx # exit 0 — casos 1–16: interface unificada de contas, cotas, troca, avisos, SSH import e remoção
python3 scripts/docs-check                                               # exit 0 — validação do grafo causal e índices CASA
```

## Human review

- Conferir na interface que conta ativa, uso das janelas de 5h/7d, estado de erro/backoff,
  alternância com reinício do Desktop, toggle de importação SSH e remoção de conta inativa são
  claros e não exibem dados sensíveis.

## Verification

```text
(fill in on close)
```
