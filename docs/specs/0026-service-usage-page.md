---
status: implemented # draft | accepted | implemented | deprecated
date: 2026-12-25
builds-on: [] # foundational ADRs. A spec CONSUMES decisions; it does not redefine them.
# prettier-ignore
implemented-by: [src/features/service-usage/ServiceUsagePage.tsx, src/locales/en/translation.json, src/locales/pt-BR/translation.json, src/router.tsx, src-tauri/capabilities/tray-menu.json]
# design-ref: <url-or-path> # UI feature: NON-normative design reference (ADR-0014).
#                             Code+snapshots win on divergence; aesthetic review is human.
---

> Convenções compartilhadas (envelope de erro, autorização, acesso a dados):
> `docs/context/CONVENTIONS.md`. Esta spec não as repete; desvia somente quando necessário.

# Uso de serviços

## Goal

Nova página **desktop-only** em `/service-usage` que exibe o uso e a cota dos provedores oficiais
(Runzivo, runners.io) e registra o estado explícito da Sengi (sem API oficial). Inclui cards de
conexão por provedor, favoritos, faixa de atenção, diálogo de adicionar conexão e confirmação ao
remover. Todos os componentes são reutilizados do repositório (padrões CASA T1): `SectionCard`,
`ProviderAccountCard`, `AccountQuotaLayout`, `ConfirmDialog`, `sonner` toast, i18n en/pt-BR e tema
claro/escuro.

## Flow

1. A página carrega os dados das APIs oficiais. Enquanto carregam, exibe estado **loading** com
   spinner.
2. Em caso de sucesso, renderiza cards de conexão por provedor (Runzivo, runners.io) e a seção da
   Sengi com estado explícito de "sem API oficial".
3. A faixa de atenção resume conexões próximas do limite e a confiabilidade dos dados.
4. "Adicionar conexão" abre diálogo (Runzivo: chave + workspace ID; runners.io: OAuth via MCP);
   "Remover" abre `ConfirmDialog`; favoritos são persistidos e aparecem na sidebar.

## Contract

- Componentes: `SectionCard`, `ProviderAccountCard`, `AccountQuotaLayout`, `ConfirmDialog`,
  `EmptyState`, `LoadingState`, `ErrorState`, `sonner` toast.
- Runzivo: autenticação por workspace API key (Bearer) na API base `https://api.runzivo.dev`; dados
  de uso são lidos pelas operações de sandbox (listar sandbox / obter uso de um sandbox). A página
  apresenta cota de uso e estado por conexão.
- runners.io: leitura via MCP remoto (`https://mcp.runners.io/mcp`) com OAuth; a ferramenta
  `get_spend` retorna minutos de runner medidos no mês UTC, por tamanho.
- Sengi: sem integração (sem API oficial de uso); a seção da página exibe o estado explícito com
  link para o painel (`https://app.sengi.run`).
- I18n: chaves `service-usage.*` em `src/locales/en/translation.json` e
  `src/locales/pt-BR/translation.json`, consumidas via `react-i18next`.
- Tema: claro/escuro via variáveis CSS do Tailwind (padrão `data-theme` no `<html>`).
- Favoritos: persistidos em IndexedDB (chave `serviceUsageFavorites`); a sidebar e a bandeja reagem
  a mudanças.

## Edge cases

| #   | WHEN                                      | THE SYSTEM SHALL                                                                                           |
| --- | ----------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| 1   | API retorna erro 401/403                  | Faixa de atenção "Não foi possível acessar a API. Verifique suas credenciais." e estado `error` nos cards. |
| 2   | Cota excedida/limite próximo              | Barra de cota em tom crítico e mensagem na faixa de atenção.                                               |
| 3   | Resposta vazia de todas as APIs           | Estado `empty` com copy "Nenhum dado disponível no momento."                                               |
| 4   | Usuário remove a última conta do provedor | Esconder a seção do provedor.                                                                              |
| 5   | Mudança de tema                           | Atualizar imediatamente cores (CSS variables).                                                             |
| 6   | Favoritos sincronizados                   | Alterações em um refletem no outro sem recarregar.                                                         |
| 7   | Diálogo de adição cancelado               | Fechar sem salvar e limpar campos.                                                                         |
| 8   | Falha ao gravar favorito                  | Toast de erro "Não foi possível salvar favorito".                                                          |

## Out of scope

- Alterar limites/gastos/caps, histórico/gráficos, notificações nativas, sync SSH, categorias
  futuras. A integração real de Runzivo (chave/workspace) e runners.io (OAuth MCP) fica para o ciclo
  de backend; neste ciclo o frontend consome dados mock.
- Revogação de tokens nas APIs externas.

## Open questions

Nenhuma para o escopo descrito.

## Definition of Done

- [x] **Design** – componentes seguem padrões repo (`docs/context/ui-guidelines.md`).
- [x] **Implement** – página `/service-usage`, cards, faixa de atenção, diálogos e favoritos
      conforme spec.
- [x] **i18n** – chaves em en e pt-BR.
- [x] **Theme** – claro/escuro funcionando.
- [x] **Favorites** – persistência em IndexedDB e sincronização.
- [x] **Data fetching** – estados loading/error/empty; mock neste ciclo.
- [x] **Verification** – `bun run check`, `bun run check:guards`, `python3 scripts/docs-check`.

```bash
bun run check
bun run check:guards
python3 scripts/docs-check
```

## Human review

- Navegar pela página, adicionar/remover conexões, mudar tema e idioma, confirmar toasts e cards.

## Verification

- [x] `bun run check` exit 0
- [x] `bun run check:guards` exit 0
- [x] `python3 scripts/docs-check` exit 0 — 50 docs, 0 errors
