---
status: accepted
date: 2026-12-03
builds-on: []
# prettier-ignore
implemented-by: [src/features/app-settings/AppPreferencesMenu.tsx, src/features/app-settings/SettingsNavigation.tsx, src/features/app-settings/index.ts]
---

# Diálogo de configurações do app

## Goal

Reunir as preferências existentes do aplicativo em um diálogo acessível a partir do controle de
preferências da interface.

## Flow

1. O usuário abre as preferências pelo controle existente e visualiza um diálogo de configurações.
2. O diálogo apresenta o tema e, no desktop, as opções de execução em segundo plano e atalho da
   bandeja.
3. O usuário altera uma preferência diretamente; para o atalho, abre o diálogo de edição existente.
4. O usuário fecha o diálogo pelo controle de fechar ou pela tecla Escape e retorna à interface.

## Contract

- O tema continua sendo aplicado e persistido pelo mecanismo existente.
- As preferências da bandeja continuam sendo lidas e persistidas pelo mecanismo desktop existente;
  uma alteração preserva os demais valores.
- O editor de atalho mantém a validação, o salvamento e o cancelamento existentes. Uma falha de
  salvamento comunica o erro sem indicar sucesso.
- Os controles de bandeja ficam disponíveis somente no aplicativo desktop. Os textos da interface
  seguem o idioma inglês adotado pelo aplicativo.
- O diálogo usa controles acessíveis por teclado, possui nome acessível e permite rolagem quando o
  conteúdo não couber na janela.

## Edge cases

| #   | WHEN                                                   | THE SYSTEM SHALL                                                                   |
| --- | ------------------------------------------------------ | ---------------------------------------------------------------------------------- |
| 1   | As preferências são abertas fora do aplicativo desktop | Mostrar o tema sem oferecer controles de bandeja.                                  |
| 2   | O usuário altera o tema                                | Aplicar o tema escolhido e manter a preferência ao reabrir.                        |
| 3   | O usuário altera a execução em segundo plano           | Persistir o valor escolhido sem alterar o atalho existente.                        |
| 4   | O usuário salva ou cancela a edição do atalho          | Preservar o comportamento existente do editor e retornar às configurações.         |
| 5   | A leitura ou a gravação de preferências desktop falha  | Informar a falha e não apresentar uma alteração como salva.                        |
| 6   | O usuário fecha o diálogo ou usa uma janela estreita   | Permitir fechar pelo teclado e manter os controles acessíveis sem cortar conteúdo. |

## Out of scope

- Criar novas preferências ou alterar a semântica das opções existentes.

## Open questions

Nenhuma para o escopo proposto.

## Definition of Done

```bash
bun run test:ts -- src/features/app-settings/AppPreferencesMenu.test.tsx # exit 0 — casos 1–6
bun run check:guards                                                     # exit 0 — guardrails de arquitetura e interface
bun run check                                                            # exit 0 — análise estática e tipos
bun run test:e2e                                                         # exit 0 — fluxos e acessibilidade no Chromium
python3 scripts/docs-check                                               # exit 0 — integridade CASA
```

## Human review

- Inspecionar o diálogo em janelas desktop padrão e estreita, nos temas claro e escuro.

## Verification

Preencher no fechamento com os resultados das verificações.
