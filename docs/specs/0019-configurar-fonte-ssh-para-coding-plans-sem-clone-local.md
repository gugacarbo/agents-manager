---
status: draft
date: 2026-12-10
builds-on: [ADR-0019, SPEC-0016]
implemented-by: [crates/claude-accounts/src/source.rs, src/features/library/LibrarySourceDialog.tsx]
---

# Configurar fonte SSH para coding plans sem clone local

## Goal

Permitir que o usuário aponte a tela **Coding plans** para um cofre criptografado hospedado em um
ambiente SSH cadastrado, lendo, monitorando e gerenciando suas contas diretamente em memória RAM a
partir desse host, sem clonar credenciais nem arquivos de estado para o disco local.

## Flow

1. Na tela **Coding plans**, o usuário abre o seletor de fonte (`Local | SSH`), seguindo o mesmo
   padrão de origem configurável da Biblioteca (`src/features/library/LibrarySourceDialog.tsx`).
2. Ao escolher **SSH**, o usuário seleciona um ambiente SSH já cadastrado, confirma ou ajusta o
   caminho remoto do cofre e informa a passphrase.
3. Se o arquivo ainda não existir no host remoto, o app confirma a passphrase e inicializa o cofre
   criptografado (diretório `0o700`, arquivo `0o600`).
4. Se o arquivo já existir, o app lê o cofre via `SshTransport`, descriptografa em memória RAM e
   exibe as contas e cotas normalmente em **Coding plans**, na barra lateral e na bandeja.
5. Ao adicionar, remover ou atualizar contas (inclusive quando um provedor OAuth renova o token), o
   backend grava a nova versão criptografada no host SSH sob lock cooperativo (`flock`) com escrita
   atômica e compare-and-swap (CAS por SHA-256).
6. O usuário pode recarregar o cofre do host SSH, travar o cofre (limpando imediatamente a memória
   RAM) ou alternar de volta para a fonte **Local** a qualquer momento, sem alterar nem remover os
   dados locais previamente existentes.

## Contract

- **Ponteiro local mínimo:** apenas `coding-plans-source.json` (contendo `kind: "local" | "ssh"`,
  `sshEnvId` e `remotePath`) é salvo no `data_dir()` XDG local. Nenhuma conta, API key, token OAuth
  ou snapshot de perfil da fonte SSH é gravado em disco ou no Secret Service local.
- **Formato do cofre remoto:** envelope JSON `version: 1` contendo parâmetros Argon2id, salt, nonce
  e ciphertext autenticado (`XChaCha20-Poly1305`). O helper remoto
  (`crates/remote/src/remote_config.py`) cria diretórios pai com `0o700`, grava o cofre com `0o600`,
  recusa symlinks e serializa `expected_sha256` + `rename` atômico com `flock`, respeitando o limite
  `LIMIT` de 1 MiB.
- **Fronteira IPC tipada (`tauri-specta`) e plataforma:** expor comandos Linux-only
  (`#[cfg(target_os = "linux")]`, alinhados aos provedores em `src-tauri/src/lib.rs`) para
  obter/definir a fonte de Coding Plans, desbloquear o cofre SSH, travar o cofre e recarregar do
  host remoto. Passphrase e segredos descriptografados nunca retornam nos DTOs de saída nem são
  emitidos em logs.
- **Estado somente em RAM:** quando a fonte ativa é `ssh`, o backend mantém o estado
  descriptografado apenas em memória protegida durante a sessão desbloqueada e limpa explicitamente
  os buffers em memória ao travar, trocar para `local` ou encerrar o app.
- **Isolamento de polling em segundo plano:** `FavoriteSidebarAccounts`, `FavoriteTrayAccounts` e o
  loop de bandeja em `src-tauri/src/tray.rs` respeitam a fonte ativa e nunca leem contas locais
  quando a fonte SSH estiver travada ou desconectada.
- **Contas via variável de ambiente:** contas de Platon (`PLATON_*`) e Meta (`META_*`, `MODEL_*`)
  configuradas por referência de variável gravam apenas o nome da variável no cofre e validam a
  existência dela no ambiente do PC atual.
- **Execução do Codex sem clone local:** na fonte SSH, `src-tauri/src/codex_accounts.rs` materializa
  apenas os arquivos mínimos de autenticação de `CODEX_HOME` (excluindo caches e logs para respeitar
  `LIMIT = 1 MiB`) em um diretório temporário em `XDG_RUNTIME_DIR` (`0o700`), falhando de forma
  fechada (fail-closed, sem fallback para `/tmp`) se `XDG_RUNTIME_DIR` não estiver disponível,
  devolvendo eventual refresh ao cofre SSH e removendo o diretório ao finalizar.
- **Independência da fonte local:** alternar entre `Local` e `SSH` nunca apaga nem mistura as contas
  armazenadas localmente com as contas do cofre SSH.

## Edge cases

| #   | WHEN                                                                                | THE SYSTEM SHALL                                                                                                                                                     |
| --- | ----------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | O usuário aponta para um caminho SSH onde ainda não existe cofre                    | Solicitar confirmação da passphrase e inicializar um novo cofre criptografado (`0o700`/`0o600`) atomicamente                                                         |
| 2   | A passphrase está incorreta ou o arquivo remoto está corrompido/adulterado          | Recusar o desbloqueio, exibir erro acionável, manter o cofre travado e não sobrescrever o arquivo remoto                                                             |
| 3   | O host SSH está inacessível ou a conexão cai                                        | Exibir estado de cofre desconectado com ação para reconectar em **Coding plans**, barra lateral e bandeja, sem fazer fallback silencioso para a fonte local          |
| 4   | O SHA-256 remoto divergiu antes de salvar uma edição ou refresh OAuth               | Reler o cofre remoto, reaplicar a mutação da conta afetada e tentar gravar novamente sob `flock`; se persistir conflito, abortar sem sobrescrever e avisar o usuário |
| 5   | O app inicia com a fonte SSH configurada e o cofre ainda está travado               | Exibir prompt de desbloqueio em **Coding plans**, pausar polling em segundo plano (barra lateral e `tray.rs`) e indicar estado travado sem expor contas              |
| 6   | O usuário trava o cofre ou volta a fonte para **Local**                             | Limpar imediatamente o estado descriptografado da RAM e restaurar a leitura das contas locais intactas                                                               |
| 7   | O caminho remoto aponta para symlink ou caminho rejeitado pelo helper remoto        | Recusar leitura e escrita com erro de segurança sem seguir o symlink                                                                                                 |
| 8   | Uma conta do cofre referencia variável de ambiente ausente no PC atual              | Exibir a conta com aviso acionável informando o nome da variável faltante no ambiente local                                                                          |
| 9   | A gravação de um refresh OAuth de volta no cofre SSH falha                          | Manter a leitura atual na sessão, sinalizar que o token renovado não foi persistido no host remoto e permitir nova tentativa                                         |
| 10  | Uma consulta do Codex em fonte SSH falha, é interrompida ou falta `XDG_RUNTIME_DIR` | Falhar de forma fechada sem usar `/tmp` quando `XDG_RUNTIME_DIR` faltar e remover o diretório efêmero mesmo em caminho de erro                                       |

## Out of scope

- **Modo offline com cache criptografado em disco:** se houver demanda por uso sem rede, será
  tratado em uma Spec dedicada (rastrear em `docs/BACKLOG.md`).
- **Alteração/rotação de passphrase do cofre:** será tratada em uma Spec futura dedicada.
- **Sincronização de conversas/sessões do Claude Code ou configs globais de agentes:** já cobertos
  por `SPEC-0005`, `SPEC-0011` e `SPEC-0012`.
- **Múltiplas chaves ou compartilhamento multiusuário:** o cofre assume uso pessoal com passphrase
  única.
- **Troca completa de cookies do Claude Desktop entre sistemas operacionais distintos:** fora do
  escopo Linux-first v1.

## Open questions

- [ ] **Escopo de provedores na v1:** restringir a v1 a **Platon, OpenRouter, Meta e Codex (via
      `XDG_RUNTIME_DIR`)** ou incluir também monitoramento de cotas OAuth do **Claude** em RAM?
      _(Atenção técnica: `crates/claude-accounts/src/source.rs` hoje não faz refresh de token OAuth
      do Claude — apenas lê o token não expirado do Claude Desktop local —, então em um segundo PC o
      token expiraria até ser reenviado. Recomendação: começar a v1 com **Platon, OpenRouter, Meta e
      Codex**, e tratar Claude em Spec seguinte com fluxo de refresh/re-criptografia.)_
- [ ] **Lembrar passphrase no Secret Service local:** oferecer opção desligada por padrão para
      salvar apenas a passphrase no Secret Service da máquina (`secret-tool`), evitando redigitação
      a cada abertura do app, ou sempre pedir a passphrase na abertura? _(Recomendação: oferecer
      checkbox opcional desligado por padrão — mantém o cofre e todas as credenciais das contas fora
      do disco local.)_
- [ ] **Caminho remoto padrão do cofre:** usar
      `~/.local/share/agents-manager-sync/coding-plans.vault.enc` como sugestão inicial no diálogo
      de fonte ou outro caminho (ex.: `~/.local/share/agents-manager/coding-plans.vault.enc`)?
      _(Recomendação: `~/.local/share/agents-manager/coding-plans.vault.enc`, mantendo consistência
      com o namespace XDG do app.)_
- [ ] **Migração na criação do primeiro cofre SSH:** quando já existem contas locais e o cofre
      remoto não existe, oferecer checkbox opcional para copiar as contas locais atuais para o novo
      cofre SSH ou sempre iniciar vazio? _(Recomendação: oferecer checkbox opcional na criação, sem
      apagar os dados locais originais.)_
- [ ] **Detecção de mudanças feitas em outro PC:** recarregar o cofre apenas sob demanda (ao
      desbloquear, em mutações e ao acionar **Refresh quotas** / **Reload**) ou fazer verificação
      periódica de hash em segundo plano? _(Recomendação: sob demanda, evitando tráfego SSH
      ocioso.)_

## Definition of Done

```bash
# Testes `coding_plans_vault` serão criados na implementação (no fechamento devem reportar > 0 testes)
cargo test -p agents-manager-remote coding_plans_vault # exit 0 — cases 1, 4, 7: criação, flock, CAS por SHA-256, 0o700/0o600 e recusa de symlink
cargo test -p agents-manager coding_plans_vault        # exit 0 — cases 1–4, 6, 8–10: Argon2id+XChaCha20-Poly1305, erro de passphrase, limpeza de RAM, env var ausente, write-back OAuth e fail-closed/limpeza de XDG_RUNTIME_DIR
bun run test:ts src/features/coding-plans              # exit 0 — cases 1–6, 8–9: seletor Local/SSH, desbloqueio, desconexão, trava, isolamento de polling (sidebar/bandeja) e avisos na UI
bun run check                                          # exit 0 — Biome, TypeScript, cargo fmt e cargo clippy
bun run check:guards                                   # exit 0 — guardrails de arquitetura, UI, tokens e TanStack
python3 scripts/docs-check                             # exit 0 — integridade CASA
```

## Human review

- No desktop Linux com dois perfis/máquinas apontando para o mesmo ambiente SSH: criar um cofre em
  uma máquina, cadastrar contas, abrir o app na segunda máquina apontando para o mesmo caminho SSH,
  desbloquear com a passphrase e confirmar que as contas e cotas aparecem sem gravar credenciais no
  `data_dir()` XDG local.
- Conferir o diálogo de fonte `Local | SSH`, o estado travado e o estado desconectado em tema claro
  e escuro na tela **Coding plans**, na barra lateral e no popover da bandeja.

## Verification

```text
(fill in on close)
```
