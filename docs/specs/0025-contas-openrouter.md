---
status: draft # draft | accepted | implemented | deprecated
date: 2026-12-23
builds-on: [] # foundational ADRs. A spec CONSUMES decisions; it does not redefine them.
# prettier-ignore
implemented-by: [src-tauri/src/openrouter_accounts.rs, src-tauri/src/openrouter_accounts/parse.rs, src-tauri/src/openrouter_accounts/quota_icon.rs, src-tauri/src/commands/openrouter_accounts.rs, src-tauri/src/quota_freshness.rs, src/features/openrouter-accounts/OpenRouterAccountsSection.tsx, src/features/openrouter-accounts/OpenRouterAddDialog.tsx, src/features/openrouter-accounts/use-openrouter-accounts.ts, src/lib/ipc/openrouter-accounts-api.ts]
# design-ref: <url-or-path> # UI feature: NON-normative design reference (ADR-0014).
#                             Code+snapshots win on divergence; aesthetic review is human.
---

<!-- cspell:ignore PKCE sanitely -->

# Contas OpenRouter

> Convenções compartilhadas (envelope de erro, autorização, acesso a dados):
> `docs/context/CONVENTIONS.md`. Esta spec não as repete; desvia somente quando necessário.

## Goal

Cadastrar contas do OpenRouter no app desktop, por chave de API colada ou por autorização no
navegador, e monitorar limite, uso e validade da chave na área de Coding plans, na sidebar e na
bandeja.

## Flow

1. Abra **Coding plans** e escolha **Add account** → OpenRouter.
2. Por padrão, o diálogo oferece **OAuth**: o app abre `openrouter.ai` no navegador com um desafio
   PKCE e aguarda o retorno em `http://localhost` no caminho `/callback`. Cancele a espera pelo
   botão do diálogo, ou aguarde até 10 minutos.
3. Ou revele o formulário de **chave de API**, informe um nome opcional e cole a chave. O app valida
   a chave antes de cadastrar; sem nome, a conta se chama **OpenRouter**.
4. Atualize uma conta pelo botão de atualização. A leitura automática também ocorre sozinha,
   respeitando a janela de frescor.
5. Para remover, confirme a ação. A remoção é só local: o app não revoga a chave no OpenRouter.

## Contract

- Chave de API: validada em `GET https://openrouter.ai/api/v1/key`. Corpos sem dados de chave ou
  respostas de rejeição não cadastram conta. Limite, uso e validade são lidos do corpo; chave sem
  limite e chave gratuita com validade são aceitas.
- OAuth: o app gera verificador PKCE e estado aleatórios; a URL de autorização aponta para
  `https://openrouter.ai/auth`, com o desafio, o estado e a URL de retorno. O código retornado só é
  aceito com o estado esperado e é trocado em `POST https://openrouter.ai/api/v1/auth/keys`. A URL
  de verificação precisa ser `https` na porta 443, com host `openrouter.ai` e sem credenciais.
- Uma conexão OAuth por vez; cancelar invalida a tentativa em andamento, e uma tentativa cancelada
  tarde não deixa conta.
- Chaves ficam no cofre do sistema (`agents-manager-openrouter`); o registro de contas fica em
  `openrouter-accounts/accounts.json` no diretório de dados, com permissões privadas. A chave e o
  código de retorno não aparecem em rótulos, erros ou no IPC.
- Leitura automática usa o mecanismo de frescor compartilhado (`quota_freshness`, 60 segundos); a
  atualização manual força a leitura.
- Falha de atualização mantém o último snapshot de uso e registra o erro; o erro persiste após
  reiniciar, mesmo sem sessão em memória.
- Remoção apaga a chave do cofre e a conta do registro; se o registro não puder ser gravado, a chave
  é restaurada no cofre.

## Edge cases

| #   | WHEN                                                        | THE SYSTEM SHALL                                                                                                                                                                                         |
| --- | ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | A chave colada está vazia ou tem várias linhas              | Recusar antes de cadastrar. Teste: `credential_input_rejects_empty_or_multiline_keys`.                                                                                                                   |
| 2   | A chave é válida, com limite, sem limite ou com validade    | Cadastrar e mostrar limite, uso e validade quando existirem. Testes: `key_response_maps_usage_limit_and_expiry`, `key_response_accepts_unlimited_and_expiring_free_keys`.                                |
| 3   | A resposta da chave não é de uma chave ou é uma rejeição    | Não cadastrar e informar falha sem expor o corpo. Teste: `key_response_rejects_non_key_bodies_and_rejections`.                                                                                           |
| 4   | Uma conta é cadastrada sem nome, ou o rótulo contém a chave | Usar o rótulo do serviço ou **OpenRouter**; o rótulo nunca repete a credencial. Testes: `labels_never_echo_the_credential`, `added_accounts_persist_and_refresh_round_trip`.                             |
| 5   | O código de retorno do OAuth tem estado diferente           | Ignorar a tentativa e continuar aguardando. Testes: `callback_codes_are_only_accepted_with_the_expected_state`, `callback_classification_requires_matching_state_to_end_the_flow`.                       |
| 6   | Chegam conexões inválidas ao retorno do OAuth               | Continuar escutando até o retorno válido. Teste: `wait_for_code_keeps_listening_after_invalid_connections`.                                                                                              |
| 7   | O usuário nega a autorização no navegador                   | Encerrar com erro que não repete a query do retorno. Teste: `callback_denials_fail_without_exposing_the_query`.                                                                                          |
| 8   | O usuário cancela enquanto a chave é gravada no cofre       | Desfazer a gravação e não cadastrar conta. Testes: `cancel_during_secret_store_is_compensated_without_account`, `late_cancel_before_secret_store_adds_no_account`.                                       |
| 9   | Uma atualização falha depois de uma leitura válida          | Manter o último snapshot, registrar o erro e mantê-lo após reiniciar. Testes: `refresh_failures_keep_the_cached_snapshot_and_record_the_error`, `refresh_error_persists_across_restart_without_session`. |
| 10  | A atualização automática ocorre dentro da janela de frescor | Reutilizar a leitura sem nova chamada. Teste: `records_and_expires_by_key`.                                                                                                                              |
| 11  | A conta pedida não existe no registro                       | Recusar com erro sem detalhes internos. Teste: `unknown_accounts_are_rejected_sanitely`.                                                                                                                 |
| 12  | O registro não pode ser gravado durante a remoção           | Restaurar a chave no cofre e informar a falha. Sem teste dedicado para a restauração.                                                                                                                    |
| 13  | O usuário confirma a remoção de uma conta                   | Remover a conta local e a chave do cofre, sem revogar a chave no OpenRouter. Teste de interface: `refreshes an account and confirms disconnect before removing it`.                                      |
| 14  | Uma ação de conta está em andamento                         | Desabilitar as ações da conta até a operação terminar. Teste: `disables account actions while busy`.                                                                                                     |
| 15  | O usuário filtra favoritas                                  | Mostrar somente as contas favoritas. Teste: `filters to favorite accounts only when favoritesOnly is set`.                                                                                               |
| 16  | O cadastro por chave falha no servidor                      | Mostrar o erro como alerta sem fechar o diálogo nem adicionar a conta. Teste: `surfaces mutation failures as an alert without closing or adding`.                                                        |
| 17  | Não há contas cadastradas                                   | Mostrar o estado vazio. Teste: `shows the empty state when there are no accounts`.                                                                                                                       |

## Out of scope

- Revogar chaves no OpenRouter ou alterar limites da chave pelo app.
- Cadastro de várias chaves por conta do OpenRouter. Acompanhar em docs/BACKLOG.md.
- Monitorar gasto histórico além do snapshot de uso retornado pela API da chave.

## Open questions

Nenhuma para o escopo descrito.

## Definition of Done

```bash
cargo test -p agents-manager openrouter                                    # exit 0 — casos 1–9, 11
cargo test -p agents-manager quota_freshness                               # exit 0 — caso 10
bun run test:ts src/features/openrouter-accounts src/features/coding-plans # exit 0 — casos 13–17
bun run check                                                              # exit 0 — análise estática e tipos
bun run check:guards                                                       # exit 0 — guardrails de arquitetura e interface
python3 scripts/docs-check                                                 # exit 0 — integridade CASA
```

## Human review

- Com uma conta real, conferir o fluxo OAuth no navegador, o cancelamento e a remoção, e confirmar
  que a chave continua válida no painel do OpenRouter após a remoção local.

## Verification

```text
(fill in on close)
```
