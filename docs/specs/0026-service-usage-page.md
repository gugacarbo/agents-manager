---
status: draft # draft | accepted | implemented | deprecated
date: 2026-12-25
builds-on: [] # foundational ADRs. A spec CONSUMES decisions; it does not redefine them.
# prettier-ignore
implemented-by: [src/features/service-usage/ServiceUsagePage.tsx, src/features/service-usage/QuotaCard.tsx, src/features/service-usage/use-usage-format.ts, src/features/service-usage/mock-data.ts, src/features/service-usage/index.ts, src/router.tsx, src/lib/utils/navigation.ts, src/locales/en/translation.json, src/locales/pt-BR/translation.json]
# design-ref: <url-or-path> # UI feature: NON-normative design reference (ADR-0014).
#                             Code+snapshots win on divergence; aesthetic review is human.
---

# Uso de serviços

> Convenções compartilhadas (envelope de erro, autorização, acesso a dados):
> `docs/context/CONVENTIONS.md`. Esta spec não as repete; desvia somente quando necessário.

## Goal

Página **desktop-only** em `/service-usage` que apresenta, com **dados de exemplo**, como ficarão as
cotas e conexões de Runzivo e runners.io, e registra que a Sengi não tem API oficial de uso. Nenhum
provedor é conectado neste ciclo: não há chamadas de rede, backend ou credenciais.

## Flow

1. Na sidebar do app desktop, abra **Uso de serviços**.
2. A página avisa que conexões e valores são exemplos e mostra faixa de atenção, cotas, conexões e a
   seção da Sengi.
3. Os filtros **Todos**, **Favoritos**, **Runzivo**, **runners.io** e **Sengi** recortam a página.
4. A estrela marca ou desmarca um favorito; **Remover** pede confirmação e retira a conexão, seu
   card de cota e o alerta correspondente.

## Contract

- Dados: `src/features/service-usage/mock-data.ts` guarda valor usado, limite, moeda, dias até
  renovar, minutos desde a atualização e tipo de autenticação. Todo texto derivado vem desses
  números.
- Perto do limite: restam 10% ou menos. Percentuais indicam sempre o que **resta**; valores em
  dinheiro indicam o que foi **usado**.
- Favoritos: estado isolado da página, não persistido. Não usa o armazenamento compartilhado de
  favoritos, que alimenta a bandeja.
- Remoção: somente em memória; reabrir a página restaura os exemplos.
- Painel da Sengi: o endereço `https://app.sengi.run/` aparece como texto selecionável, sem link (o
  webview do Tauri não abre links externos).
- Fora do Tauri, `/service-usage` redireciona para `/` e o link não aparece.
- Textos em `service-usage.*` (en e pt-BR); moeda, percentual e tempo relativo via `Intl` com o
  idioma resolvido.

## Edge cases

| #   | WHEN                                       | THE SYSTEM SHALL                                                                                           |
| --- | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| 1   | Uma conexão é removida                     | Retirar a linha, o card de cota e o alerta. Teste: `removes the quota card together with its ...`.         |
| 2   | Um filtro de provedor ou favoritos é usado | Aplicar o recorte a linhas, cotas e alerta. Teste: `applies the %s filter to rows, quotas and alert`.      |
| 3   | O filtro é Sengi                           | Mostrar só a seção da Sengi, além do aviso de exemplo. Teste: `shows only the Sengi section ...`.          |
| 4   | Não há favoritos no filtro Favoritos       | Mostrar "Nenhum favorito ainda."; em outros filtros vazios, mensagem neutra.                               |
| 5   | Nenhuma conexão visível está perto do fim  | Não mostrar a faixa de atenção. Testes: `derives the attention strip and quota wording ...`, `handles %s`. |
| 6   | Um favorito é alterado                     | Não gravar em `coding-plans-favorite-accounts`. Teste: `keeps favorites out of the shared store`.          |
| 7   | A rota é aberta fora do Tauri              | Redirecionar para `/`. Teste: `redirects to the home page outside Tauri`.                                  |

## Out of scope

Trabalho futuro, não implementado neste ciclo:

- Integração real com Runzivo e runners.io (credenciais, backend e rede).
- Diálogo de adicionar conexão e botão de atualização.
- Estados de carregamento e de erro.
- Persistência de conexões e favoritos.
- Sincronização com sidebar e bandeja.

## Open questions

Nenhuma para o escopo descrito.

## Definition of Done

```bash
bun run test:ts src/features/service-usage src/lib/utils/navigation.test.ts # exit 0 — casos 1–7
bun run check                                                               # exit 0 — análise estática e tipos
bun run check:guards                                                        # exit 0 — guardrails de arquitetura e interface
python3 scripts/docs-check                                                  # exit 0 — integridade CASA
```

## Human review

- No app desktop, abrir a página em temas claro e escuro e nos dois idiomas, filtrar, favoritar e
  remover uma conexão.

## Verification

```text
(fill in on close)
```
