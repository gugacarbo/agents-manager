---
status: accepted
date: 2026-12-03
builds-on: [ADR-0013, ADR-0015]
# prettier-ignore
implemented-by: [src/features/coding-plans/CodingPlansPage.tsx, src/features/coding-plans/use-coding-plans-page.ts, src/lib/hooks/provider-account-queries.ts, src/features/coding-plans/index.ts]
---

# Centralizar contas de coding plans

## Goal

Dar acesso às contas de Claude Desktop e Codex, às suas cotas e às ações de gerenciamento em uma
única tela do app desktop. Cada provedor integrado pode aparecer no inventário, no filtro e no
seletor de cadastro.

## Flow

1. O usuário abre **Coding plans** na barra lateral e vê em **All providers** as contas agrupadas
   por provedor. Cada conta mostra os dados disponíveis de identificação, plano, status, cotas e
   horários de renovação.
2. O usuário pode selecionar **Claude** ou **Codex** para ver as contas e as opções daquele
   provedor.
3. **Add account** abre o seletor de provedor na visão geral. Com um provedor selecionado, o botão
   inicia diretamente o fluxo de cadastro correspondente.
4. **Refresh quotas** atualiza os provedores na visão corrente. Os cartões continuam oferecendo
   atualização por conta e as ações específicas de cada provedor.

## Contract

- A navegação do desktop oferece uma única entrada **Coding plans**. Os links `/accounts/claude` e
  `/accounts/codex` levam à tela unificada com o provedor correspondente selecionado.
- Cada provedor mantém seus próprios fluxos de cadastro, autenticação, gerenciamento e atualização.
  Para Claude, valem as ações de troca, remoção e importação de chats e a opção de importação SSH.
  Para Codex, vale o fluxo de reconexão com verificação de identidade. Consulte a
  [SPEC-0011](0011-alternar-contas-monitorar-cotas-e-importar-sessoes-do-claude-desktop-no-diretorio-padrao.md)
  e a [SPEC-0013](0013-cadastrar-e-monitorar-cotas-de-contas-do-codex.md).
- As janelas e os horários de renovação são exibidos por conta. O percentual e o rótulo seguem a
  preferência de cotas da [SPEC-0015](0015-preferencia-de-exibicao-de-cotas.md).
- O cadastro inicial oferece Claude e Codex. O filtro e o seletor de cadastro refletem a lista de
  provedores integrados no app.

## Edge cases

| #   | WHEN                                                           | THE SYSTEM SHALL                                                                                            |
| --- | -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| 1   | Existem contas de Claude e Codex                               | Exibir os dois grupos em **All providers** e restringir as contas ao grupo selecionado quando houver filtro |
| 2   | O usuário abre um link anterior de Claude ou Codex no desktop  | Exibir **Coding plans** com o filtro correspondente e destacar a entrada unificada na navegação             |
| 3   | O usuário aciona **Add account** sem filtro ou com filtro      | Pedir a escolha do provedor na visão geral ou iniciar o cadastro do provedor já selecionado                 |
| 4   | Um provedor ainda carrega ou falha                             | Mostrar carregamento ou erro com tentativa de recuperação no grupo, mantendo os demais acessíveis           |
| 5   | A leitura termina com sucesso e a visão está vazia             | Exibir **No accounts yet** e manter **Add account** disponível para a visão corrente                        |
| 6   | O usuário aciona **Refresh quotas** na visão geral ou filtrada | Atualizar os provedores da visão corrente e apresentar falhas no grupo correspondente                       |
| 7   | O usuário abre um link de contas fora do runtime desktop       | Redirecionar à página inicial e manter a entrada **Coding plans** fora da navegação web                     |
| 8   | Uma conta tem dados de cota parciais ou desatualizados         | Mostrar os dados disponíveis e o estado da leitura, respeitando a preferência de cotas                      |

## Open questions

Nenhuma para o escopo proposto.

## Definition of Done

```bash
bun run test:ts                                   # exit 0 — casos 1–8: filtros, links, cadastro, estados independentes, atualização e cotas
bun run test:e2e tests/e2e/codex-accounts.spec.ts # exit 0 — casos 1–3: navegação e cadastro simulado, com axe e capturas em tema claro e escuro
bun run check                                     # exit 0 — análise estática, tipos e formatação Rust
bun run check:guards                              # exit 0 — guardrails de arquitetura e interface
python3 scripts/docs-check                        # exit 0 — integridade CASA
```

## Human review

- Abrir a visão geral e alternar entre Claude e Codex no app desktop. Conferir a leitura das cotas e
  a hierarquia das ações em tema claro e escuro, na largura padrão e com a janela estreita.
- Conferir se a escolha do provedor antecede o cadastro na visão geral e se as ações particulares
  continuam disponíveis no grupo correspondente.

## Verification

Preencher no fechamento com os resultados do DoD e da revisão humana.
