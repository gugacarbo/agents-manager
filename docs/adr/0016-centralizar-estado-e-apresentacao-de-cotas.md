---
status: accepted
date: 2026-12-04
builds-on: [ADR-0001, ADR-0013]
superseded-by: null
deciders: []
---

# Centralizar estado e apresentação de cotas

## Context and Problem

O menu da bandeja e a janela principal mostram as mesmas contas Claude em WebViews separados. A
sidebar e o ícone da bandeja também calculavam independentemente a apresentação das cotas, com
regras que podiam divergir.

## Decision Drivers

- Manter uma fonte compartilhada de estado e uma única regra de apresentação para cada conta.
- Atualizar ambas as janelas sem duplicar consultas de cotas e preservar a preferência do usuário.
- Manter dados privados fora do IPC e a interface responsiva durante operações externas.

## Considered Options

### Option 1 — Cálculos e consultas independentes em cada janela

**Pros:** Implementação localizada em cada superfície.

**Cons:** Regras, leituras e estados transitórios podem divergir entre janelas e ícone.

### Option 2 — Estado e apresentação compartilhados no backend

**Pros:** O backend publica o mesmo estado e aplica a mesma regra de apresentação às superfícies.

**Cons:** As janelas dependem do IPC e mantêm cópias locais transitórias para renderização.

## Decision

Centralizar no backend o estado publicado das contas Claude e o cálculo de apresentação de cotas,
compartilhando seus resultados com o ícone da bandeja e com as janelas pelo IPC.

## Consequences

- As janelas mantêm caches locais derivados, atualizados pelo estado publicado pelo backend.
- A preferência de exibição é comunicada ao backend e não altera as leituras de consumo.
- Regras de preenchimento, limiares e alerta semanal são compartilhadas entre sidebar e ícone.
- O IPC continua limitado aos dados de conta e cotas necessários à interface.

## Confirmation

```bash
cargo test -p agents-manager --lib # exit 0 — apresentação e publicação do estado
bun run test:ts                    # exit 0 — preferência e sincronização nas janelas
python3 scripts/docs-check         # exit 0 — integridade CASA
```
