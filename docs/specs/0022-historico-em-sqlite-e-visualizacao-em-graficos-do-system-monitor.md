---
status: accepted
date: 2026-12-15
builds-on: [ADR-0001, ADR-0020, ADR-0021]
implemented-by: [src-tauri/src/system_monitor, src/features/system-monitor]
---

# Histórico em SQLite e visualização em gráficos do System Monitor

## Goal

Persistir continuamente as leituras do System Monitor em SQLite embarcado
(`data_dir()/system-monitor.db`) enquanto o aplicativo desktop estiver rodando, e oferecer uma tela
dedicada (`/system-monitor`) aberta a partir do widget da sidebar com gráficos interativos por
métrica, seletor de período (`15m`, `1h`, `6h`, `24h`, `7d`, `30d`), retenção configurável (padrão 7
dias), resumo por minuto do histórico com mais de 24 horas e ação para limpar o histórico.

## Flow

1. Ao iniciar o aplicativo desktop, um coletor em segundo plano no backend Rust grava periodicamente
   amostras do System Monitor no banco SQLite em `data_dir()/system-monitor.db` (inclusive quando a
   janela principal está minimizada na bandeja) enquanto o interruptor do monitor estiver ligado, e
   expurga amostras mais antigas que a retenção configurada (padrão `7` dias). Com o interruptor
   desligado, o coletor não amostra, não grava amostras e não consulta sensores externos até ser
   religado.
2. Na sidebar desktop, o usuário clica no cabeçalho, em qualquer linha de métrica ou no ícone
   compacto (quando a sidebar está recolhida) do System Monitor para navegar até `/system-monitor`.
3. A tela `/system-monitor` exibe os cartões com gráficos de séries temporais (CPU, RAM & SWAP, GPU,
   Network, Storage e Consumo de energia) filtrados pelo período selecionado (`15m`, `1h`, `6h`,
   `24h`, `7d` e, quando a retenção é de 30 dias, `30d`) e atualizados automaticamente enquanto
   aberta.
4. O usuário pode ajustar o período de visualização, alterar a retenção (`1`, `7` ou `30` dias) —
   tanto na tela quanto na seção System Monitor de Configurações — ou limpar o histórico completo
   mediante confirmação em `ConfirmDialog`.
5. Em segundo plano, amostras com mais de 24 horas são trocadas por um resumo por minuto com a média
   e o pico de cada métrica.

## Contract

### Persistência SQLite e coleta contínua no backend Rust

- O módulo `src-tauri/src/system_monitor/storage.rs` gerencia `<data_dir>/system-monitor.db` via
  `rusqlite` (`bundled`), inicializando `PRAGMA journal_mode = WAL`, `PRAGMA synchronous = NORMAL` e
  o schema versionado:
  - Tabela `samples`: `timestamp_ms INTEGER PRIMARY KEY` (epoch UTC em ms) e colunas numéricas
    anuláveis para `cpu_percent`, `ram_percent`, `ram_used_bytes`, `ram_total_bytes`,
    `swap_percent`, `swap_used_bytes`, `swap_total_bytes`, `gpu_percent`, `gpu_vram_used_bytes`,
    `gpu_vram_total_bytes`, `gpu_temp_celsius`, `net_rx_bytes_per_sec`, `net_tx_bytes_per_sec`,
    `storage_percent`, `storage_used_bytes`, `storage_total_bytes`, `storage_read_bytes_per_sec`,
    `storage_write_bytes_per_sec`, `power_watts` e `power_sources_json`.
  - Tabela `meta`: chave-valor persistindo `retention_days` (padrão `7`, valores aceitos `1`, `7`,
    `30`).
- Tabela `summaries` (schema `2`): `bucket_ms INTEGER PRIMARY KEY` (início do minuto UTC),
  `sample_count` e, para cada métrica numérica de `samples`, `<métrica>_sum`, `<métrica>_n`
  (leituras presentes) e `<métrica>_max`. `power_sources_json` não é resumido. A tabela `samples`
  não muda.
- Um gravador em background iniciado em `configure_app` (`src-tauri/src/lib.rs`) coleta e persiste
  amostras (intervalo padrão de gravação de 5 segundos para equilibrar granularidade e tamanho do
  banco) enquanto o processo desktop estiver ativo **e o interruptor do monitor estiver ligado**
  (`src-tauri/src/system_monitor/recorder.rs`). Executa expurgo de amostras anteriores a
  `now - retention_days` periodicamente e na inicialização, inclusive com o monitor desligado.
- Resumo do histórico (`src-tauri/src/system_monitor/summary.rs`):
  - Só minutos inteiros que terminam antes de `relógio de retenção - 24 h` são resumidos. Uma thread
    própria, também com o monitor desligado, roda 2 minutos após o início do app (tempo para o
    sistema corrigir um relógio errado) e depois a cada 5 minutos. A abertura do banco só cria a
    tabela; a conversão de um banco existente acontece nessa thread.
  - Cada lote cobre até 60 minutos (no máximo 720 amostras), em uma transação que soma no resumo e
    apaga as amostras, com pausa de 20 ms entre lotes. Repetir ou interromper não conta amostra duas
    vezes nem perde dados. Amostra que chega depois para um minuto já resumido (relógio atrasado) é
    somada a ele.
  - A média é a soma dividida pelas leituras presentes (nas taxas, cada leitura vale o mesmo); sem
    leitura, o valor é nulo, nunca zero. Minuto sem amostras não gera linha.
  - Ao final, se houver ao menos 1 MiB livre e ele for um quarto do arquivo, `VACUUM` e checkpoint
    devolvem o espaço ao sistema.
  - A retenção (`bucket_ms` anterior ao corte) e a limpeza apagam as duas tabelas. `sampleCount`
    conta as amostras registradas, resumidas ou não; `oldestTimestampMs` pode ser o início do minuto
    mais antigo.
  - Consultas de histórico usam uma conexão somente leitura (WAL), em uma transação que lê as duas
    tabelas; sem ela (histórico em memória) ou se ela falhar, usam a conexão de escrita.
- Compatibilidade com versões sem resumo: elas abrem o banco, gravam em `samples` e ignoram
  `summaries`. Nelas, o histórico com mais de 24 horas já resumido não aparece, e "limpar histórico"
  não apaga os resumos, que voltam a aparecer ao atualizar o app.
- Limite conhecido: depois de reiniciar o sistema não há referência de relógio; um relógio adiantado
  que não seja corrigido antes da primeira execução resume cedo demais as amostras anteriores (os
  valores são preservados como média e pico).
- O interruptor (`systemMonitorEnabled` em `preferences.json`, padrão ligado) é lido na
  inicialização, antes de qualquer janela abrir, e é a única fonte de verdade para o gravador
  (`src-tauri/src/system_monitor/switch.rs`, `src-tauri/src/preferences_file.rs`). A escrita é
  atômica e mescla os campos existentes do arquivo, então salvar outras preferências não o perde.
  Desligar interrompe o ciclo em curso no mesmo instante (sem esperar o intervalo); ligar retoma a
  amostragem imediatamente, primeiro preparando os deltas de CPU, rede e disco, de modo que a
  primeira linha gravada cubra um intervalo completo. O período desligado aparece como lacuna no
  gráfico (`insertGapPoints`), nunca como linha. O histórico gravado é mantido.
- Enquanto o interruptor está desligado, o ícone de monitor da bandeja recebe um snapshot vazio e
  mostra "sem leitura" em vez de congelar no último valor. Ele não dispara amostragem própria; as
  leituras ao vivo usadas pelo ícone não reiniciam o gravador. O comando `get_system_metrics` também
  não amostra enquanto o interruptor está desligado: devolve um snapshot vazio, sem ler sensores nem
  executar `nvidia-smi`. Uma amostra já lida quando o interruptor é desligado é descartada, sem
  gravação nem exibição.
- O expurgo não usa o relógio de parede cru. A cada ciclo de expurgo o gravador salva uma referência
  de relógio (`clock_reference` na tabela `meta`: relógio de retenção, uptime do sistema e `boot_id`
  do kernel). Na inicialização e ao alterar a retenção, o instante usado é
  `min(relógio de parede, referência + uptime decorrido)` quando o `boot_id` é o mesmo
  (`src-tauri/src/system_monitor/clock.rs`). Assim, um relógio adiantado em 8 dias ao abrir o app
  não apaga o histórico, e uma ausência real de duas semanas ainda expira a retenção normalmente.
  Após reinicialização do sistema não há referência comparável e o relógio de parede é usado.
- Danos no arquivo são tratados em `src-tauri/src/system_monitor/recovery.rs`. Na abertura, o
  `PRAGMA quick_check` só roda quando a abertura do arquivo falha, porque no caminho normal ele
  custa 130–160 ms com 30 dias de retenção (518 mil linhas, 66 MB, cache quente) e até 1,6 s com
  cache frio. Se ele reportar dano, ou o SQLite responder com erro de corrupção, o arquivo é movido
  para `<nome>.corrupt-<ms>` (junto com `-wal` e `-shm`) e um histórico novo começa. Dano que só
  aparece depois é detectado pela primeira leitura ou gravação que falhar: durante o uso, o
  `quick_check` da conexão decide, e só dano reportado move o arquivo (um erro de gravação com o
  arquivo íntegro, como disco cheio ou bloqueio, não move nada). Um banco bloqueado, ocupado ou sem
  espaço nunca é movido. Se o novo arquivo não puder ser criado, o histórico segue em memória. São
  mantidas no máximo 3 cópias `.corrupt-*`; as mais antigas são apagadas, para que danos repetidos
  não encham o disco.
- `get_system_monitor_storage_info` expõe `persistent`. Quando é `false`, o histórico vale só até o
  app fechar, e `/system-monitor` mostra o aviso "O histórico não está sendo salvo".
- O relógio de retenção avança também durante o período desligado, sem passar do relógio de parede,
  para que a retenção de 1, 7 ou 30 dias continue correspondendo ao tempo real.
- Comandos IPC tipados (`#[tauri::command]` + `#[specta::specta]`) expostos via `tauri-specta` e
  encapsulados em `src/lib/ipc/system-monitor.ts` com validação `zod`:
  - `get_system_monitor_enabled() -> bool`: retorna o interruptor atual do gravador.
  - `set_system_monitor_enabled(enabled: bool) -> bool`: grava `systemMonitorEnabled` primeiro e só
    então altera o gravador. Se a gravação falhar, retorna erro e o gravador permanece no estado
    anterior.
  - `migrate_system_monitor_enabled(enabled: bool) -> bool`: grava o valor legado somente se não
    houver valor salvo, e retorna o valor em vigor.
  - `get_system_metrics_history(range_secs: u32, max_points: u32) -> SystemMetricsHistoryResponse`:
    retorna `points: Vec<SystemMetricsHistoryPoint>` ordenados por `timestampMs` crescente dentro de
    `[now - range_secs, now]`. Quando há mais registros do que `max_points`, ou o intervalo inclui
    resumos, agrega em buckets de tempo uniformes (média ponderada pelas leituras e pico), com
    `points.len() <= max_points` e, havendo resumos, buckets de cerca de um minuto ou mais. Cada
    ponto que representa mais de uma amostra traz `peaks`.
  - `get_system_monitor_storage_info() -> SystemMonitorStorageInfo`: retorna `sampleCount`,
    `dbSizeBytes`, `retentionDays` e `oldestTimestampMs` (`Option<f64>`).
  - `set_system_monitor_retention(retention_days: u32) -> SystemMonitorStorageInfo`: valida
    `retention_days` (`1`, `7` ou `30`), persiste em `meta`, expurga imediatamente amostras fora da
    nova janela e retorna o resumo atualizado.
  - `clear_system_monitor_history() -> SystemMonitorStorageInfo`: remove todas as linhas de
    `samples`, executa checkpoint/compactação segura e retorna o resumo atualizado
    (`sampleCount: 0`).
- Nenhum campo `specta::Type` usa `u64`/`i64` (usando `f64` para timestamps/bytes e `u32` para
  contagens/configurações) para compatibilidade com `Typescript::default()`.

### Tela `/system-monitor`, gráficos e navegação

- Nova rota `/system-monitor` em `src/router.tsx` (restrita ao runtime desktop; fora do desktop
  redireciona para `/`), acessível ao clicar no cabeçalho, em qualquer linha ou no indicador
  recolhido do `SidebarSystemMonitor`.
- `src/features/system-monitor/SystemMonitorPage.tsx` segue o arquétipo **Lista / Inventário** de
  `docs/context/ui-guidelines.md`:
  - `PageShell` (`width="wide"`) com título curto (`1–3` palavras), subtítulo <= 110 caracteres e
    ação primária única de atualizar no slot `actions`.
  - `ActionToolbar` com seletor de janela (`15m`, `1h`, `6h`, `24h`, `7d`; `30d` só com retenção de
    30 dias), seletor de retenção (`1d`, `7d`, `30d`), indicador discreto de amostras/tamanho do
    banco e botão secundário para limpar histórico que abre `ConfirmDialog`.
  - Grade responsiva de `SectionCard` com gráficos construídos via `ChartContainer`, `ChartTooltip`
    e `ChartTooltipContent` (`src/components/ui/chart.tsx` + `recharts`) usando exclusivamente
    tokens semânticos do design system (`--chart-1`..`--chart-5` via `ChartConfig` — zero cores
    literais):
    1. **CPU** (`%`)
    2. **RAM & SWAP** (`%` em duas séries)
    3. **GPU** (`%` e temperatura quando presente)
    4. **Network** (`Download` e `Upload` em bytes/s)
    5. **Storage** (uso `%` e I/O leitura/escrita)
    6. **Consumo de energia** (`W`)
  - Onde a série é agregada, cada gráfico desenha também o pico como linha fina pontilhada, com o
    valor no tooltip e a nota "linhas pontilhadas: maior leitura de cada intervalo"; o máximo do
    período nos KPIs considera os picos.
  - Trata explicitamente os 4 estados (`LoadingState`, `ErrorState` com tentativa de recuperação,
    `EmptyState` quando não há amostras no período e estado populado).
  - Quando uma métrica específica não possui leituras válidas no período (ex.: sem GPU, sem SWAP ou
    sem sensores de energia), o cartão exibe indicação limpa de indisponibilidade sem inventar
    zeros.
- A seção `SystemMonitorSetting.tsx` em Configurações também exibe o resumo de armazenamento,
  seletor de retenção e botão de limpar histórico com `ConfirmDialog`.
- Todas as strings visíveis existem simultaneamente em `en` e `pt-BR`, e timestamps/números usam
  `Intl.DateTimeFormat` e `Intl.NumberFormat` com `i18n.resolvedLanguage`.

## Edge cases

| #   | WHEN                                                                               | THE SYSTEM SHALL                                                                                                                     |
| --- | ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | O aplicativo desktop inicia pela primeira vez sem banco SQLite existente           | Criar `data_dir()/system-monitor.db` em modo WAL com retenção padrão de 7 dias e iniciar a gravação contínua.                        |
| 2   | O usuário clica no widget do System Monitor (expandido ou recolhido) na sidebar    | Navegar para `/system-monitor` mantendo o estado da sidebar intacto.                                                                 |
| 3   | O usuário alterna a janela de tempo (`15m`, `1h`, `6h`, `24h`, `7d`)               | Consultar o histórico para o novo intervalo e atualizar todos os gráficos e eixos de tempo formatados pelo locale.                   |
| 4   | O intervalo selecionado possui mais amostras brutas que `max_points`               | Agregar em buckets uniformes no backend retornando no máximo `max_points` pontos ordenados sem travar a interface.                   |
| 5   | Não há amostras salvas no período selecionado (ou logo após limpar o histórico)    | Exibir `EmptyState` claro na tela de gráficos sem erro nem gráficos quebrados.                                                       |
| 6   | Uma métrica não possui leituras válidas no período (ex.: sem SWAP, GPU ou energia) | Mostrar indicação de sensor indisponível no cartão correspondente sem plotar zeros artificiais.                                      |
| 7   | O usuário altera a retenção (ex.: de `7` para `1` dia)                             | Persistir o novo valor no SQLite, expurgar imediatamente amostras mais antigas que a nova janela e atualizar os contadores.          |
| 8   | O usuário solicita limpar o histórico                                              | Exigir confirmação em `ConfirmDialog`; ao confirmar, remover todas as amostras, exibir toast de sucesso e zerar a contagem.          |
| 9   | O usuário cancela a limpeza no `ConfirmDialog`                                     | Manter todas as amostras no SQLite sem alteração.                                                                                    |
| 10  | A leitura ou limpeza do histórico falha no backend                                 | Exibir `ErrorState` (em leitura) ou `toast.error` (em ação) sem apresentar a operação como concluída.                                |
| 11  | A rota `/system-monitor` é acessada fora do runtime desktop (preview web)          | Redirecionar para `/` sem disparar chamadas IPC de SQLite.                                                                           |
| 12  | O idioma alterna entre `en` e `pt-BR`                                              | Atualizar títulos, rótulos de gráficos, legendas, tooltips, diálogos e formatação de horários/números via `Intl.*`.                  |
| 13  | O monitor é desligado com um ciclo de gravação em andamento                        | Interromper o ciclo no mesmo instante, sem nova amostragem, nova gravação ou consulta a sensores externos.                           |
| 14  | O monitor fica desligado por um período e depois é religado                        | Retomar a amostragem imediatamente com deltas preparados; a primeira linha surge em até um intervalo; o período aparece como lacuna. |
| 15  | O aplicativo reinicia com o monitor desligado                                      | Não gravar amostras enquanto estiver desligado, manter o histórico existente e executar o expurgo de retenção na inicialização.      |
| 17  | O relógio de parede está adiantado na inicialização (ex.: 8 dias)                  | Expurgar pela referência salva mais o uptime decorrido, preservando o histórico recente.                                             |
| 18  | O arquivo do histórico está danificado na abertura ou durante o uso                | Mover o arquivo para `.corrupt-<ms>`, começar um histórico novo e manter `persistent: true` quando o arquivo novo for criado.        |
| 19  | O banco está bloqueado, ocupado ou o disco está cheio                              | Não mover o arquivo; registrar sem persistência (`persistent: false`) e mostrar o aviso em `/system-monitor`.                        |
| 20  | O monitor está desligado e o histórico é movido para o lado ou fica em memória     | Reiniciar mantendo o monitor desligado, porque o interruptor vem de `preferences.json`, não do banco.                                |
| 16  | Gravar o interruptor do monitor falha                                              | Manter o gravador no estado anterior e devolver erro, sem interromper nem iniciar a coleta.                                          |
| 21  | Um minuto é resumido, com leituras ausentes em parte ou em todas as amostras       | Guardar média e pico só das leituras presentes; métrica sem leitura fica nula, nunca zero.                                           |
| 22  | Há amostras nas últimas 24 h do relógio de retenção                                | Mantê-las na taxa original; resumir só minutos inteiros anteriores ao corte.                                                         |
| 23  | O resumo roda de novo, é interrompido ou chega amostra atrasada                    | Produzir os mesmos resumos, sem contar duas vezes nem perder amostras.                                                               |
| 24  | A retenção expira ou o usuário limpa o histórico                                   | Apagar também os resumos e manter a contagem correta.                                                                                |
| 25  | O período consultado mistura resumos e amostras                                    | Devolver pontos em espaçamento uniforme, sem criar lacunas falsas e mantendo as reais.                                               |
| 26  | Um banco da versão anterior é aberto                                               | Abrir sem converter, converter em segundo plano em lotes e devolver o espaço liberado.                                               |
| 27  | Uma escrita está em andamento durante uma consulta de histórico                    | Responder pela conexão somente leitura, sem esperar.                                                                                 |
| 28  | A retenção é menor que 30 dias                                                     | Não oferecer `30d`; se estava selecionado, voltar para `7d`.                                                                         |

## Out of scope

- Exportação de histórico em CSV/JSON (pode ser avaliada em spec futura no `docs/BACKLOG.md`).
- Alertas/notificações de limiar (ex.: aviso de CPU > 90% ou disco cheio).
- Coleta e persistência histórica de máquinas remotas via SSH.
- Sparklines embutidos dentro da sidebar (a sidebar permanece compacta com barras conforme
  `SPEC-0021`).

## Open questions

Nenhuma para o escopo proposto (escolhas de tela dedicada `/system-monitor`, gravação contínua em
SQLite com retenção padrão de 7 dias e limpeza confirmada definidas com o proprietário em
2026-12-15).

## Definition of Done

```bash
cargo test --workspace system_monitor                                     # exit 0 — casos 1, 4, 7, 8, 13–19: schema SQLite WAL, inserção, bucketing/downsampling, retenção, limpeza, ausência de amostras com o monitor desligado, retomada, persistência entre reinícios, migração e falha de gravação; casos 21–27: resumo, média e pico, conversão, espaço e leitura concorrente
bun run test:ts -- src/features/system-monitor/SystemMonitorPage.test.tsx # exit 0 — casos 3, 5, 6, 8–10, 12, 14, 28: gráficos, períodos, retenção, ConfirmDialog, estados, lacuna de pausa e i18n
bun run test:ts -- src/components/shell/SidebarSystemMonitor.test.tsx     # exit 0 — caso 2: navegação para /system-monitor pelo widget expandido e recolhido
bun run check:guards                                                      # exit 0 — guardrails de arquitetura, UI, tokens, tamanho, stories e i18n
bun run check                                                             # exit 0 — Biome, tsc, cargo fmt e cargo clippy (-D warnings)
bun run test:e2e                                                          # exit 0 — regressão visual e acessibilidade (axe-core) em temas claro/escuro
python3 scripts/docs-check                                                # exit 0 — integridade CASA (ADR-0021 + SPEC-0022)
```

## Human review

- Inspecionar `/system-monitor` nos temas claro e escuro, em viewport desktop padrão e estreito,
  validando legibilidade dos 6 gráficos, tooltips e seletor de período.
- Validar no desktop Linux real a gravação contínua no `system-monitor.db`, a navegação a partir da
  sidebar e a limpeza confirmada via `ConfirmDialog`.

## Verification

Revisão em `rev2/desktop` (Linux, toolchain do repositório), comandos reais:

- `cargo test --workspace` — exit 0; 587 testes passaram (inclui
  `committed_typescript_bindings_are_up_to_date`).
- `cargo test --workspace system_monitor` — exit 0; 49 testes passaram, incluindo o interruptor
  desligado sobrevivendo a histórico movido para o lado e a histórico em memória após reinício.
- `cargo test -p agents-manager --lib preferences_file` — exit 0; 4 testes (interruptor, campos
  desconhecidos preservados, arquivo corrompido, migração).
- `cargo fmt --all -- --check` e `cargo clippy --workspace --all-targets -- -D warnings` — exit 0.
- `cargo clippy --workspace --all-targets --target aarch64-apple-darwin -- -D warnings` — exit 0.
- `bun run check:guards` — exit 0 (`check-rust-file-size`: 195 arquivos; `commands/preferences.rs`
  segue no teto de 637 linhas).
- `bun run check` — exit 0 (Biome com avisos, sem erros; tsc; `cargo fmt --check`; clippy
  `-D warnings`).
- `python3 scripts/docs-check` — exit 0 (48 docs, 0 erros).
- `bun run test:ts` (Vitest completo) — 704 passaram, 13 falharam, todas em `src/App.test.tsx` (erro
  `Expected enabled to be a boolean` em `TraySystemMonitorIcons`, arquivo de tray). As mesmas 13
  falham no commit anterior às mudanças desta revisão (90dd366), portanto não são causadas por elas.
  Atualização: `src/App.test.tsx` passa na `main` atual; essas falhas não existem mais.
- Medição do `PRAGMA quick_check(1)` (binário de teste em release, SQLite empacotado): 518.400
  linhas (30 dias, 66 MB) levam 130–160 ms com cache quente e 1,6 s com cache frio; 120.960 linhas
  (7 dias, 15 MB) levam 35–45 ms. Por isso o check só roda após falha de abertura.

Não executado nesta revisão: `bun run test:e2e` (Playwright, regressão visual e axe) e a revisão
humana listada acima.

- `bun run test:ts -- src/features/system-monitor src/lib/hooks/system-monitor src/components/shell/SidebarSystemMonitor`
  cobre o DoD desta spec.

### Resumo por minuto (`rest/desktop`)

- `cargo test --workspace` — exit 0; 607 testes passaram.
- `cargo clippy --workspace --all-targets -- -D warnings`, nativo e `aarch64-apple-darwin` — exit 0.
- `bun run check:guards`, `spell`, `knip`, `format:check`, `tsc --noEmit`, Vitest do system monitor,
  settings e shell — exit 0. Não executados: Playwright e a revisão visual dos gráficos.
- Medição (release, Linux, cache quente, 30 dias de amostras a cada 5 s, todas as métricas
  preenchidas, 180 pontos): arquivo 110,3 MB antes e 18,0 MB depois; consulta de 24 h 16 → 21 ms, 7
  dias 104 → 45 ms, 30 dias 445 → 136 ms. Conversão: 696 lotes em 2,2 s, o maior com 34 ms, e 170 ms
  para devolver o espaço; abertura do banco 1,4 ms.
