---
status: accepted
date: 2026-12-10
builds-on: [SPEC-0015, SPEC-0016, SPEC-0017]
# prettier-ignore
implemented-by: [src-tauri/src/meta_accounts.rs, src-tauri/src/meta_accounts/refresh.rs, src-tauri/src/commands/meta_accounts.rs, src/features/meta-accounts/MetaAccountDialog.tsx, src/features/meta-accounts/MetaAccountsSection.tsx]
---

# Cadastrar e monitorar contas Meta em Coding plans

## Goal

Cadastrar contas Meta (Muse) no app desktop por API key pay-as-you-go ou por login OAuth próprio da
assinatura Muse Code, e monitorar as janelas de uso de 5 horas e semanal ao lado das contas de
Claude, Codex e Platon.

## Flow

1. Abra **Coding plans**, selecione **Meta** ou escolha Meta em **Add account**.
2. Para a assinatura, use **Sign in with Meta**: o app inicia um fluxo OAuth device-code próprio,
   exibe o código do usuário e a URL de verificação, e conclui sozinho quando a aprovação no
   navegador termina. Opcionalmente, informe uma variável de ambiente (`META_API_KEY` ou
   `MODEL_API_KEY`) ou cole uma chave em um campo mascarado para o modo pay-as-you-go — o app
   verifica a chave antes de cadastrar.
3. Atualize a leitura por conta ou pelo botão **Refresh quotas** da visão corrente.
4. Remova o cadastro local quando não precisar mais monitorá-lo.

## Contract

- Referências de ambiente aceitam nomes nos namespaces `META_` e `MODEL_` com letras maiúsculas
  ASCII, dígitos ou sublinhado. A chave precisa estar no ambiente do processo desktop.
- O cadastro pay-as-you-go valida a chave com `GET /v1/models`; a Meta não publica endpoint de uso
  para API keys, então o cartão mostra estado e um link para o dashboard de uso, sem barra de quota
  inventada.
- O login OAuth usa o grant device-code (RFC 8628) contra `auth.meta.com` com polling respeitando
  `authorization_pending` e `slow_down`; o token de acesso fica no Secret Service
  (`agents-manager-meta`) e nunca cruza o IPC.
- As cotas da assinatura vêm de `POST https://api.meta.ai/muse-code/key` com o token OAuth: plano
  (`subs_tier_name` sem o prefixo "Muse Code "), janelas de 5 horas e semanal com percentual,
  duração e renovação. Janela ausente na resposta é exibida como indisponível, nunca como zero.
- O endpoint de quota é com limite de taxa, sem contrato público: chamadas repetidas dentro de cinco
  minutos reutilizam a última resposta ou o último erro, e campos inesperados são ignorados.
- O app não configura agentes nem dispara inferências no cadastro ou na atualização de cotas.

## Edge cases

| #   | WHEN                                                                        | THE SYSTEM SHALL                                                                |
| --- | --------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| 1   | O usuário escolhe Meta na visão geral ou no filtro                          | Abrir o cadastro da Meta e incluir a conta na visão apropriada                  |
| 2   | A variável falta, a chave falha ou o cofre falha                            | Exibir um erro acionável sem salvar uma conta inválida                          |
| 3   | O login device-code expira, é negado ou é cancelado                         | Encerrar a tentativa e permitir iniciar um novo login                           |
| 4   | A conta não tem assinatura Muse Code ativa                                  | Recusar o login OAuth e informar que a assinatura está inativa                  |
| 5   | A resposta de quota omite uma janela                                        | Exibir apenas a janela retornada; sem janela alguma, informar indisponibilidade |
| 6   | Uma atualização falha depois de uma leitura válida                          | Manter a leitura da sessão, sinalizar desatualização e permitir tentar de novo  |
| 7   | O usuário remove uma conta cadastrada                                       | Remover a entrada local e, se aplicável, a credencial do cofre                  |
| 8   | Há uma conta Meta por assinatura cadastrada, ou o usuário vai entrar em uma | Avisar que a cota vem de um endpoint não documentado e pode parar de funcionar  |

## Open questions

Nenhuma.

## Definition of Done

```bash
cargo test -p agents-manager meta_accounts                           # exit 0 — cases 2, 4, 5
bun run test:ts src/features/meta-accounts src/features/coding-plans # exit 0 — cases 1–7
bun run check                                                        # exit 0
bun run check:guards                                                 # exit 0
python3 scripts/docs-check                                           # exit 0
```

## Human review

No desktop Linux, conferir os dois modos de cadastro, o fluxo de aprovação no navegador, as janelas
de 5 horas e semanal com a preferência de uso/restante, e o cartão pay-as-you-go sem barra.

## Verification

Em 2026-12-10: `cargo test -p agents-manager meta_accounts` (4 testes), suíte completa do pacote (80
testes), `bun run test:ts src/features/meta-accounts src/features/coding-plans` (20 testes),
`bun run check`, `bun run check:guards`, `bun run spell`, `bun run knip`, `bun run format:check` e
`python3 scripts/docs-check` verdes localmente. O fluxo device-code contra `auth.meta.com` e a
leitura de `subs_usage` dependem de conta real e não foram exercitados contra a API ao vivo.
