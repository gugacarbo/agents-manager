---
status: draft # draft | accepted | implemented | deprecated
date: 2026-12-23
builds-on: [] # foundational ADRs. A spec CONSUMES decisions; it does not redefine them.
# prettier-ignore
implemented-by: [src-tauri/src/commands/ai_models.rs, src-tauri/src/secret_store.rs, src/features/ai-models/AiModelsPage.tsx, src/features/ai-models/model-families.ts, src/features/ai-models/model-metrics.ts, src/features/ai-models/model-providers.ts, src/features/ai-models/ModelComparison.tsx, src/features/app-settings/AiModelsSetting.tsx, src/lib/ipc/ai-models.ts, src/router.tsx]
# design-ref: <url-or-path> # UI feature: NON-normative design reference (ADR-0014).
#                             Code+snapshots win on divergence; aesthetic review is human.
---

# Catálogo de modelos de IA

> Convenções compartilhadas (envelope de erro, autorização, acesso a dados):
> `docs/context/CONVENTIONS.md`. Esta spec não as repete; desvia somente quando necessário.

## Goal

Permitir que o usuário consulte, filtre e compare modelos de linguagem do catálogo do Artificial
Analysis (qualidade, custo e velocidade), com uma chave de API configurada pelo próprio usuário e um
cache local para reabrir a página sem nova consulta.

## Flow

1. Abra **Configurações** e informe a chave do Artificial Analysis no campo mascarado. A chave vai
   para o cofre do sistema (`agents-manager-artificial-analysis`); a interface só recebe se ela
   existe.
2. Abra **Modelos de IA** (`/ai-models`). Sem chave, a página mostra o aviso e o botão para abrir as
   configurações. Com chave e sem catálogo salvo, a página pede uma atualização.
3. Clique em **Atualizar**. O app busca todas as páginas do catálogo gratuito e salva o resultado no
   armazenamento local com a data da atualização.
4. Pesquise por nome ou criador, filtre por provedor, mostre só modelos com qualidade, custo e
   velocidade completos, e alterne entre gráfico e tabela.
5. Selecione modelos para comparar. Sem seleção, o gráfico usa a lista filtrada. Variações de
   esforço do mesmo modelo podem ser agrupadas.

## Contract

- Comando `fetch_ai_models`: lê a chave do cofre, consulta
  `GET https://artificialanalysis.ai/api/v2/language/models/free` com o cabeçalho `x-api-key` e o
  parâmetro `page`, e continua enquanto `pagination.has_more` for verdadeiro. Limites: no máximo 100
  páginas, 4 MiB por página, 120 segundos no total e 30 segundos por requisição. Redirecionamentos
  não são seguidos.
- Comando `save_ai_key`: valida a chave antes de gravar (sem vazio, sem caractere de controle, sem
  espaço interno, até 16 KiB). `ai_key_configured` só informa se existe uma chave.
- A chave nunca entra no cache de mutações do React Query nem no `localStorage`.
- Cache: chave `ai-models-aa-v1` no `localStorage`, no formato `{ models, updated }`. Um cache que
  não passa na validação é descartado e a página começa vazia.
- Modelos com data inválida ou campos malformados são rejeitados pela validação do cache.
- Efforts entre parênteses são agrupados somente quando o criador e as configurações de prompt
  coincidem; sufixos arbitrários não são interpretados como esforço.
- Comparação sem limite de quantidade; os melhores valores de cada métrica são destacados.

## Edge cases

| #   | WHEN                                                                      | THE SYSTEM SHALL                                                                                                                                                                                            |
| --- | ------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Não existe chave configurada                                              | Desabilitar a atualização e oferecer o caminho para as configurações. Teste: `offers settings when the key is missing`.                                                                                     |
| 2   | O cofre não pode ser consultado                                           | Mostrar erro com ação de tentar de novo, sem tratar a chave como ausente. Teste: `offers retry when the keyring cannot be checked`.                                                                         |
| 3   | A chave existe e não há catálogo salvo                                    | Pedir uma atualização. Teste: `asks for a refresh when configured without a catalog`.                                                                                                                       |
| 4   | A chave tem vazio, caractere de controle ou espaço interno                | Recusar antes de gravar no cofre. Teste: `rejects_invalid_keys_before_storage`.                                                                                                                             |
| 5   | A chave é salva pela configuração                                         | Enviar pelo IPC sem colocar a chave no cache de mutações. Teste: `saves through IPC without putting the key in the mutation cache`.                                                                         |
| 6   | Uma página do catálogo excede 4 MiB                                       | Interromper a busca com erro de resposta grande demais. Teste: `pages_larger_than_the_limit_are_rejected`.                                                                                                  |
| 7   | A API responde com HTTP diferente de sucesso, JSON inválido ou sem `data` | Mostrar erro e manter o catálogo anterior sem gravar resposta parcial. Sem teste dedicado.                                                                                                                  |
| 8   | A busca ultrapassa 100 páginas ou 120 segundos                            | Encerrar com erro de tempo ou de quantidade, sem gravar o resultado parcial. Sem teste dedicado.                                                                                                            |
| 9   | O cache salvo tem datas inválidas ou modelos malformados                  | Descartar o cache e não exibir dados parciais. Teste: `rejects invalid dates and malformed models`.                                                                                                         |
| 10  | O cache salvo tem o campo de velocidade da versão 3                       | Aceitá-lo como válido. Teste: `accepts valid cached models with v3 speed`.                                                                                                                                  |
| 11  | O usuário pesquisa ou filtra por provedor                                 | Restringir gráfico e tabela ao resultado e manter a seleção ao alternar a visão. Testes: `filters search and supports keyboard chart selection`, `preserves selection and filters between chart and table`. |
| 12  | Nenhum modelo está selecionado                                            | Plotar o catálogo filtrado; ao selecionar modelos, restringir o gráfico a eles. Teste: `plots catalog models until selection narrows the chart`.                                                            |
| 13  | O usuário compara vários modelos                                          | Aceitar qualquer quantidade e destacar os melhores valores. Teste: `allows unlimited comparison and highlights the best values`.                                                                            |
| 14  | Variações de esforço do mesmo modelo e configuração                       | Agrupá-las na mesma família. Teste: `connects known effort levels for the same model and settings`.                                                                                                         |
| 15  | Criadores ou configurações diferentes com o mesmo nome base               | Mantê-los em famílias separadas. Teste: `keeps distinct providers, prompt settings and models separate`.                                                                                                    |
| 16  | O nome traz sufixo sem esforço reconhecido ou o criador está ausente      | Não inferir esforço nem agrupar. Teste: `does not infer effort from arbitrary suffixes or missing creators`.                                                                                                |
| 17  | A atualização termina com sucesso                                         | Gravar o catálogo e a data no cache local, substituindo o anterior. Sem teste dedicado.                                                                                                                     |

## Out of scope

- Outras fontes de catálogo além do Artificial Analysis.
- Cotação ao vivo de preços e cobrança por token. O valor mostrado é o do último catálogo salvo.
- Exportação do catálogo em arquivo. Acompanhar em docs/BACKLOG.md.

## Open questions

Nenhuma para o escopo descrito.

## Definition of Done

```bash
cargo test -p agents-manager ai_models                                                    # exit 0 — casos 4, 5, 6
bun run test:ts src/features/ai-models src/features/app-settings/AiModelsSetting.test.tsx # exit 0 — casos 1–3, 5, 9–16
bun run check                                                                             # exit 0 — análise estática e tipos
bun run check:guards                                                                      # exit 0 — guardrails de arquitetura e interface
python3 scripts/docs-check                                                                # exit 0 — integridade CASA
```

## Human review

- Com uma chave real, conferir a atualização, o cache após reabrir a página e o gráfico com e sem
  seleção, nos temas claro e escuro.

## Verification

```text
(fill in on close)
```
