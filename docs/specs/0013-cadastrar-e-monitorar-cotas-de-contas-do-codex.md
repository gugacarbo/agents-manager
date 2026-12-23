---
status: accepted
date: 2026-12-03
builds-on: [ADR-0015]
# prettier-ignore
implemented-by: [src-tauri/src/codex_accounts.rs, src-tauri/src/codex_accounts/quota.rs, src-tauri/src/codex_accounts/refresh.rs, src-tauri/src/commands/codex_accounts.rs, src/features/codex-accounts/CodexAccountsSection.tsx, src/features/codex-accounts/use-codex-accounts.ts]
---

# Cadastrar e monitorar cotas de contas do Codex

## Goal

Permitir que o usuário cadastre várias contas do ChatGPT usadas com o Codex e acompanhe suas cotas
em uma tela do Agents Manager no Linux.

## Flow

1. O usuário abre **Coding plans** e localiza o grupo **Codex** na visão geral ou seleciona o filtro
   **Codex**. O grupo mostra as contas cadastradas e a última leitura de cada uma. A navegação
   unificada segue a [SPEC-0016](0016-centralizar-contas-de-coding-plans.md).
2. Em **Adicionar conta**, o app inicia o login oficial no navegador por meio de
   `account/login/start` e aguarda `account/login/completed`. Após sucesso, confirma a sessão
   ChatGPT com `account/read`, registra o perfil e solicita a primeira leitura de cotas.
3. A tela mostra o e-mail e o plano quando fornecidos pelo Codex. Os indicadores de cota mostram o
   percentual usado, a duração e a próxima renovação de cada janela quando esses dados existem.
4. O usuário pode atualizar uma conta ou todas. A tela também consulta cotas ao abrir e
   periodicamente enquanto estiver aberta, respeitando o intervalo de espera de cada conta.
5. Quando a sessão exige novo login, o cartão oferece **Reconectar**. O app autentica em um perfil
   temporário e só substitui a sessão do cartão após validar a nova sessão e confirmar sua
   associação à conta selecionada.

## Contract

- O login é gerenciado pelo Codex. Cada cadastro tem um identificador interno e um perfil local
  independente. O uso do recurso preserva as sessões da CLI e do Desktop que estão fora do Agents
  Manager.
- `account/rateLimits/read` é a fonte das cotas. A tela usa os grupos retornados por
  `rateLimitsByLimitId`, quando disponíveis, ou o grupo de `rateLimits`. Cada grupo pode ter janelas
  primária e secundária. Rótulos, períodos e horários de renovação refletem a resposta do Codex.
- O app registra a hora da última consulta bem-sucedida junto à leitura por conta. A lista de contas
  e as leituras permanecem disponíveis após fechar e reabrir o app. Ausência de leitura aparece como
  indisponibilidade. Uma falha posterior marca a leitura anterior como desatualizada.
- Uma conta tem no máximo uma consulta de cotas em andamento. Atualizações manuais e automáticas
  respeitam o mesmo intervalo de espera quando o serviço limita as requisições.
- Uma reconexão compara a identidade estável da conta quando ela estiver disponível nas duas
  sessões. Se a comparação apontar outra conta ou outro workspace, a sessão anterior é preservada.
  Se a comparação for inconclusiva, a tela apresenta os dados de identificação disponíveis e pede
  confirmação antes da substituição. Uma substituição confirmada invalida a leitura anterior até que
  a nova sessão obtenha suas cotas.

## Edge cases

| #   | WHEN                                                                                   | THE SYSTEM SHALL                                                                                                                |
| --- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| 1   | O usuário conclui o login em duas contas ChatGPT                                       | Cadastrar perfis independentes e exibir as cotas obtidas da sessão de cada perfil, inclusive após reabrir o app                 |
| 2   | O usuário cancela o login, o login expira ou o navegador falha ao abrir                | Encerrar a tentativa, limpar o perfil temporário e oferecer nova tentativa, preservando as contas cadastradas                   |
| 3   | O Codex omite e-mail, plano, grupo, janela ou horário de renovação                     | Exibir os dados disponíveis e sinalizar os campos de cota indisponíveis, sem preenchê-los com valores fictícios                 |
| 4   | Uma consulta falha por indisponibilidade temporária do processo, da rede ou do serviço | Sinalizar a falha no cartão, manter a última leitura com sua data e continuar atualizando as demais contas                      |
| 5   | O serviço limita as consultas ou dois pedidos de atualização coincidem                 | Aplicar espera por conta quando indicada ou necessária, compartilhar a consulta em andamento e preservar as leituras anteriores |
| 6   | A sessão exige novo login                                                              | Sinalizar a reconexão no cartão, manter a última leitura e continuar atualizando outras contas                                  |
| 7   | O login de reconexão é cancelado, identifica outra conta ou retorna identidade incerta | Preservar a sessão anterior até concluir um login válido e verificar ou confirmar a associação conforme o contrato              |
| 8   | O Codex está ausente ou é incompatível com os métodos de conta utilizados              | Exibir orientação para instalar ou atualizar o Codex e manter acessíveis as leituras já registradas                             |
| 9   | Um perfil privado é acessado como configuração ou um erro do processo contém segredos  | Bloquear o acesso direto ou via link simbólico e apresentar apenas o erro normalizado                                           |

## Out of scope

- Troca da conta do Codex Desktop ou da CLI iniciada fora do Agents Manager.
- Importação de uma sessão existente, de conversas ou de configurações entre perfis.
- Histórico diário de tokens, faturamento de API e integração das contas com a bandeja do sistema.

## Open questions

Nenhuma para o escopo proposto.

## Definition of Done

```bash
cargo test --workspace     # exit 0 — casos 1–2 e 4–9: protocolo, persistência, falhas, concorrência, reconexão e isolamento
bun run test:ts            # exit 0 — casos 1–8: navegação, cadastro, janelas opcionais, leitura anterior e estados da interface
bun run check              # exit 0 — análise estática, tipos e formatação Rust
bun run check:guards       # exit 0 — guardrails de arquitetura e interface
bun run test:e2e           # exit 0 — acesso à tela de contas e fluxos simulados no Chromium
python3 scripts/docs-check # exit 0 — integridade CASA
```

## Human review

- Em Linux, cadastrar duas contas ChatGPT autorizadas com o Codex Desktop aberto, comparar as
  janelas e horários com as informações de uso do Codex e confirmar que a sessão aberta no Desktop
  continua utilizável.
- Reabrir o Agents Manager, atualizar as duas contas, cancelar uma tentativa de reconexão e concluir
  outra para a conta correta. Conferir a identificação da conta, os estados de falha e a leitura das
  cotas em tema claro e escuro.

## Verification

```text
Preencher no fechamento com os resultados do DoD e da revisão humana.
```
