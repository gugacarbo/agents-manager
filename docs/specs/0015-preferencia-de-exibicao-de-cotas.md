---
status: accepted
date: 2026-12-03
builds-on: [ADR-0001]
# prettier-ignore
implemented-by: [src/features/app-settings/QuotaDisplaySetting.tsx, src/lib/hooks/quota-display.ts, src/lib/hooks/quota-gauge-colors.ts, src-tauri/src/commands/preferences.rs]
---

# Preferência de exibição de cotas

## Goal

Permitir que o usuário escolha uma apresentação consistente das cotas do Claude e do Codex.

## Flow

1. O usuário abre Settings e escolhe a apresentação de cotas: padrão do serviço, usado ou restante.
2. A preferência passa a valer nas telas de contas, sidebar e bandeja e permanece após reiniciar.
3. O usuário pode alterar a opção novamente a qualquer momento.

## Contract

- O padrão inicial é o padrão do serviço: usado para Claude e restante para Codex.
- Usado e restante apresentam, respectivamente, o percentual usado e seu complemento até 100.
  Rótulos, valores acessíveis e preenchimento das barras e anéis expressam a opção exibida.
- A preferência altera somente a apresentação; não modifica leituras nem efetua consultas
  adicionais.
- A indicação visual de proximidade do limite continua baseada na utilização real.
- Uma cota sem leitura permanece indisponível, sem apresentar zero ou 100 como valor real.

## Edge cases

| #   | WHEN                                                          | THE SYSTEM SHALL                                                                  |
| --- | ------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| 1   | O usuário escolhe usado ou restante                           | Aplicar a escolha aos dois serviços e às suas superfícies de cota.                |
| 2   | O usuário escolhe padrão do serviço                           | Mostrar usado para Claude e restante para Codex.                                  |
| 3   | A aplicação é reiniciada ou a preferência está ausente        | Restaurar a escolha salva ou usar o padrão do serviço quando não existir escolha. |
| 4   | Uma janela de cota está indisponível                          | Mostrar indisponibilidade sem inventar percentual ou barra preenchida.            |
| 5   | A cota tem valor fracionário ou está nos limites de 0% e 100% | Mostrar o complemento corretamente, sem erro de arredondamento visível.           |
| 6   | O armazenamento da preferência falha                          | Preservar a escolha anterior e informar o erro.                                   |

## Out of scope

- Alterar fontes de dados de cota, renovação, coleta ou autenticação.

## Open questions

Nenhuma para o escopo proposto.

## Definition of Done

```bash
bun run test:ts            # exit 0 — casos 1–6: preferência e apresentação das cotas
bun run check              # exit 0 — análise estática e tipos
bun run check:guards       # exit 0 — guardrails de arquitetura e interface
bun run test:e2e           # exit 0 — interface e acessibilidade no Chromium
python3 scripts/docs-check # exit 0 — integridade CASA
```

## Human review

- Conferir as três opções com cotas do Claude e do Codex e nos temas claro e escuro.

## Verification

Preencher no fechamento com os resultados das verificações.
