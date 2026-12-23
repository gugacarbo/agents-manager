---
status: accepted
date: 2026-12-04
builds-on: [ADR-0018, SPEC-0015, SPEC-0016]
# prettier-ignore
implemented-by: [src-tauri/src/platon_accounts.rs, src-tauri/src/platon_accounts/usage_parse.rs, src-tauri/src/commands/platon_accounts.rs, src/features/platon-accounts/PlatonAccountsSection.tsx, src/features/platon-accounts/PlatonUsageBudgets.tsx]
---

# Monitorar consumo e limites da Platon em Coding plans

## Goal

Cadastrar chaves da Platon no app desktop e consultar consumo, limites e renovação ao lado das
contas de Claude e Codex.

## Flow

1. Abra **Coding plans**, selecione **Platon** ou escolha Platon em **Add account**.
2. Informe o nome da variável de ambiente (por padrão `PLATON_LLM_KEY`) ou cole a chave em um campo
   mascarado. O app verifica o consumo antes de cadastrar e identifica a conta pelo alias.
3. Atualize a leitura por conta ou pelo botão **Refresh quotas** da visão corrente. Opcionalmente,
   execute **Test rate limits** para conferir os limites de taxa da conta.
4. Remova o cadastro local quando não precisar mais monitorá-lo.

## Contract

- Referências de ambiente aceitam nomes no namespace `PLATON_` com letras maiúsculas ASCII, dígitos
  ou sublinhado. A chave precisa estar no ambiente do processo desktop.
- As cotas vêm de `GET /usage/api/usage`. O cartão mostra gasto total, estado, tetos, renovação no
  horário local e percentuais conforme a preferência do app (padrão da Platon: usado).
- Orçamentos separados para modelos automáticos e específicos aparecem separadamente. Planos usam o
  fator de créditos da resposta. Pay as you go exibe saldo em USD sem renovação.
- O teste de taxa só dispara uma inferência quando solicitado. Após confirmar acesso e preço zero
  para `auto-free`, faz uma única chamada mínima e apresenta limites e valores restantes de RPM, TPM
  e concorrência com o horário da amostra. Campos ausentes ficam indisponíveis.
- O app não configura agentes nem dispara inferências no cadastro ou na atualização de cotas.

## Edge cases

| #   | WHEN                                                 | THE SYSTEM SHALL                                                                   |
| --- | ---------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 1   | O usuário escolhe Platon na visão geral ou no filtro | Abrir o cadastro da Platon e incluir a conta na visão apropriada                   |
| 2   | A variável falta, a chave falha ou o cofre falha     | Exibir um erro acionável sem salvar uma conta inválida                             |
| 3   | A API informa janelas, orçamentos separados ou saldo | Exibir a modalidade retornada e aplicar a preferência de percentual                |
| 4   | Uma atualização falha depois de uma leitura válida   | Manter a leitura da sessão, sinalizar desatualização e permitir tentar de novo     |
| 5   | O teste não pode usar auto-free ou faltam cabeçalhos | Não inferir sem confirmação de acesso e preço zero e indicar valores indisponíveis |
| 6   | O usuário remove uma chave cadastrada                | Remover a entrada local e, se colada, a credencial do cofre                        |

## Open questions

Nenhuma.

## Definition of Done

```bash
cargo test -p agents-manager platon                                    # exit 0 — cases 2, 3, 5
bun run test:ts src/features/coding-plans src/features/platon-accounts # exit 0 — cases 1–5
bun run test:e2e tests/e2e/platon-accounts.spec.ts                     # exit 0 — cases 1, 3–6
bun run check                                                          # exit 0
bun run check:guards                                                   # exit 0
python3 scripts/docs-check                                             # exit 0
```

## Human review

No desktop Linux, conferir os dois tipos de cadastro, a preferência de uso/restante, o horário de
renovação e o teste explícito de taxa.

## Verification

Preencher com a evidência executada no fechamento.
