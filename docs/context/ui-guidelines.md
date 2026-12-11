# Diretrizes de UI e UX

Diretrizes atuais de arquitetura visual, densidade, texto e verificação para a interface desktop do
`agents-manager`.

## Arquétipos de Tela

Toda tela em `src/features/<domínio>/*Page.tsx` deve aderir a um dos três arquétipos canônicos e
reutilizar os padrões bloqueados em `src/components/patterns/`:

- **Lista / Inventário**: visão de coleções, tabelas ou cartões (ex.: agentes, projetos, regras,
  ambientes). Usa `PageShell` (`width="standard"` ou `width="wide"`), `ActionToolbar` opcional para
  busca/filtros e `SectionCard` (`flush` para tabelas/listas ou padrão para cartões/conteúdo).
- **Split Workspace**: edição mestre-detalhe, comparação ou inspeção lado a lado (ex.: editor de
  configurações, diff, biblioteca). Usa `PageShell` (`width="wide"`), `ActionToolbar` para controles
  contextuais e `SectionCard` para painéis estruturados.
- **Formulário / Preferências**: configuração focada em leitura linear e alterações pontuais. Usa
  `PageShell` (`width="narrow"` ou `width="standard"`) com seções agrupadas em `SectionCard`.

Padrões estruturais obrigatórios:

- `PageShell` (`width="standard" | "narrow" | "wide"`): raiz obrigatória de todo `*Page.tsx`.
- `ActionToolbar` (`surface="plain" | "card"`): barra padrão para busca, filtros e ações
  secundárias.
- `SectionCard` (`flush` para tabelas/listas; padrão com padding para demais conteúdos): contêiner
  de seção.
- `SplitWorkspace`: layout mestre-detalhe / editor lado a lado via `Resizable`.
- `ListRow`: linha padrão de listas dentro de `SectionCard flush`.
- `ConfirmDialog`: diálogo modal padrão para confirmações.
- `EmptyState`, `ErrorState` e `LoadingState`: estados assíncronos e vazios obrigatórios.

## Orçamento de Texto (Copy Budget)

- **Idioma**: `en` é o catálogo de referência em `src/lib/i18n` e o idioma dos textos da interface;
  `pt-BR` é empacotado como tradução. Documentação interna segue em português.
- **Título da página (`PageShell.title`)**: 1–3 palavras.
- **Subtítulo (`PageShell.description`)**: opcional; quando presente, limite a 1 frase curta (máximo
  de 90–110 caracteres). **Proibido** explicar detalhes de implementação, caminhos internos
  (`~/.config/...`) ou efeitos colaterais operacionais no subtítulo — mova detalhes técnicos para
  `Tooltip`, `Alert` contextual ou confirmação no momento da ação.
- **Botões**: verbo + objeto (1–2 palavras, ex.: `Refresh`, `Add project`, `Preview sync`).
- **`EmptyState`**: título curto + no máximo 1 frase + CTA direto, sem repetir o subtítulo da
  página.

## Hierarquia Visual e Densidade Desktop

- **Ação primária única**: no máximo **1 botão primário** (`variant="default"`) visível por tela,
  posicionado no slot `actions` do `PageShell`/`PageHeader`. Ações secundárias usam `outline` ou
  `ghost`.
- **Dimensionamento consistente de `Button`**: não aplique overrides arbitrários de altura ou
  padding (ex.: evite `h-10` em botões de feature); use apenas `size="sm" | "default"`.
- **Cobertura dos 4 estados**: toda tela com dados assíncronos deve tratar explicitamente `loading`,
  `error`, `empty` e `populated`.

## Feedback e Confirmações

- **Toast (`sonner`) para feedback de ações**: confirmações transitórias de sucesso ou status
  (salvou, adicionou, removeu, sincronizou, copiou) usam `toast.success(...)` / `toast.error(...)`
  em vez de banners fixos que poluem o layout.
- **Erro inline para carregamento ou conflito**: falhas de leitura, validação de formulário ou
  conflito de arquivo usam `ErrorState` ou `Alert` inline com ação de recuperação.
- **`ConfirmDialog` para confirmações**: toda ação destrutiva (excluir item, remover
  projeto/ambiente/conta) ou disruptiva (reiniciar Claude Desktop) exige `ConfirmDialog` — proibido
  usar `window.confirm` ou confirmações inline improvisadas.

## Mini UI Brief Obrigatório

Antes de criar ou refatorar qualquer tela, declare um bloco conciso de 5 itens:

1. **Arquétipo**: `Lista / Inventário`, `Split Workspace` ou `Formulário / Preferências`.
2. **Ação primária única e posição**: qual é o único CTA `variant="default"` e onde fica no
   `PageShell`/`PageHeader`.
3. **Hierarquia**: o que precisa ficar visível em 2 segundos vs. o que fica sob demanda (`Tooltip`,
   `Alert`, diálogo ou painel secundário).
4. **Copy exata**: título, subtítulo (se houver), rótulos dos botões e conteúdo do `EmptyState`.
5. **Patterns reutilizados**: lista explícita de componentes de `src/components/patterns/`
   aplicados.

## Tela de Referência (Golden Page)

`src/features/agents/AgentsPage.tsx` é a referência canônica de estrutura (`PageShell` +
`SectionCard` + `EmptyState`/`ErrorState`/`LoadingState`), ritmo visual e densidade desktop.
Consulte essa tela ao calibrar novas páginas ou refatorações.

## Organização e Nomes de Arquivos

- **Onde cada componente vive**: primitivas shadcn em `src/components/ui/` (geradas pelo CLI, não
  reorganizar), composições de tela em `src/components/patterns/`, partes do shell do app (barra de
  título, tema, bandeja, atualização, preferências, marca) em `src/components/shell/` e blocos de
  domínio reutilizáveis (`CodeEditor`, `AccountPlanBadge`, `FavoriteAccountButton`, `AgentCard`) em
  `src/components/widgets/`. Componentes usados por uma única tela ficam em
  `src/features/<domínio>/`.
- **Nomes de arquivos**: componentes React em `PascalCase.tsx` (`AccountPlanBadge.tsx`, com a story
  `AccountPlanBadge.stories.tsx` ao lado); módulos sem JSX em `kebab-case.ts`
  (`use-library-sync.ts`), inclusive testes e stories desses módulos
  (`use-platon-accounts.test.tsx`); diretórios em kebab-case. A única exceção é
  `src/components/ui/`, que segue o padrão kebab-case do shadcn. A convenção é exigida por
  `scripts/guards/check-naming-conventions.ts`.

## Verificação Visual Obrigatória

Compilar e passar testes automatizados não encerra uma tarefa de UI. Antes de concluir, inspecione a
tela renderizada (`bun run storybook` ou `bun run dev:web`) e execute `bun run test:e2e` (Playwright
com `axe-core` e captura visual em temas claro e escuro), validando:

- Ausência de texto excessivo ou redundante.
- Hierarquia clara de botões (apenas um CTA primário visível).
- Alinhamento e respiro em largura desktop padrão e em viewport estreito.
- Contraste e legibilidade nos temas claro e escuro.
