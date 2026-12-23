---
status: accepted
date: 2026-12-15
builds-on: [ADR-0001, ADR-0020]
implemented-by:
  [
    src-tauri/src/commands/system_monitor.rs,
    src/components/shell/SidebarUsagePanel.tsx,
    src/lib/hooks/system-monitor-preferences.ts,
    src/lib/ipc/system-monitor.ts,
  ]
---

# Monitor de sistema configurável no footer da sidebar

## Goal

Exibir no footer da sidebar desktop, imediatamente abaixo da lista de providers favoritos e acima do
botão de Configurações, um monitor de sistema compacto e configurável que mostra em tempo real o
consumo de CPU, RAM, SWAP, GPU, Network, Storage e consumo de energia, com controle rápido em
popover no próprio widget e seção dedicada no diálogo de Configurações.

## Flow

1. No aplicativo desktop, a sidebar exibe o System Monitor no painel único de uso
   (`src/components/shell/SidebarUsagePanel.tsx`), abaixo das contas favoritas e acima do rodapé com
   `AppPreferencesMenu`. Contas e métricas dividem o mesmo título e recolhem juntas.
2. Cada métrica habilitada aparece em uma linha compacta com ícone, rótulo, valor atual formatado
   conforme o locale do i18n e mini barra de progresso (para métricas percentuais: CPU, RAM, SWAP,
   GPU e Storage). A barra é neutra no uso normal, muda para a cor de aviso a partir de 75% e para a
   crítica a partir de 90%.
3. Ao passar o cursor ou focar uma métrica, um `Tooltip` exibe detalhes adicionais (ex.: núcleo e
   load average de CPU, GiB usados/totais de RAM e SWAP, VRAM e temperatura de GPU, taxas de
   download/upload de Network, espaço usado e I/O leitura/escrita de Storage, e lista de sensores
   somados no consumo de energia).
4. O usuário pode clicar no botão de configuração do widget para abrir um popover rápido e ligar ou
   desligar o monitor, alternar cada métrica individualmente e escolher o intervalo de atualização
   (`1s`, `2s`, `5s`, `10s`).
5. As mesmas opções ficam disponíveis na seção dedicada do diálogo de Configurações
   (`src/features/app-settings/` + `AppPreferencesMenu.tsx`), sincronizadas imediatamente com o
   widget e persistidas localmente entre reinicializações.
6. Quando a sidebar está recolhida (`state="collapsed"`), o monitor compacta-se em um único botão
   indicador com tooltip resumindo as métricas ativas, sem estourar a largura da barra lateral.

## Contract

### Coleta no backend Rust e fronteira IPC

- Um comando IPC tipado `get_system_metrics` em `src-tauri/src/commands/system_monitor.rs`,
  registrado no `specta_builder` em `src-tauri/src/lib.rs`, retorna um snapshot estruturado
  (`SystemMetricsSnapshot`) consumido exclusivamente via wrapper validado com `zod` em
  `src/lib/ipc/system-monitor.ts`.
- Toda coleta de telemetria ocorre no backend Rust sem `unsafe` (`unsafe_code = "forbid"`), sem
  `unwrap()`/`expect()` e sem privilégios de superusuário.
- No Linux (alvo principal v1):
  - **CPU**: percentual de utilização `0..=100` calculado por delta entre leituras de `/proc/stat`,
    acompanhado da contagem de núcleos lógicos e load average (`/proc/loadavg`) para o tooltip.
  - **RAM**: bytes usados, bytes totais e percentual via `/proc/meminfo` (`MemTotal`,
    `MemAvailable`).
  - **SWAP**: bytes usados, bytes totais e percentual via `/proc/meminfo` (`SwapTotal`, `SwapFree`);
    quando `SwapTotal == 0`, reporta swap ausente/indisponível sem divisão por zero.
  - **GPU**: leitura best-effort sem root via sysfs DRM (`/sys/class/drm/card*/device/` —
    `gpu_busy_percent`, `mem_info_vram_used`, `mem_info_vram_total`, `hwmon` de temperatura) ou
    fallback `nvidia-smi` quando presente; quando nenhum sensor de GPU estiver disponível, retorna
    `null`.
  - **Network**: taxas `rxBytesPerSec` e `txBytesPerSec` calculadas por delta de `/proc/net/dev`
    excluindo loopback (`lo`).
  - **Storage**: percentual e bytes usados/totais do sistema de arquivos raiz (`/`) via `statvfs`,
    mais taxas `readBytesPerSec` e `writeBytesPerSec` calculadas por delta de `/proc/diskstats` para
    exibição no tooltip.
  - **Consumo de energia**: soma em watts (`watts`) dos sensores legíveis sem root disponíveis na
    máquina (bateria em `/sys/class/power_supply/BAT*`, `intel-rapl` quando legível, ou sensores
    `hwmon` de potência como `amdgpu`), sempre acompanhada da lista `sources` (`label`, `watts`)
    para o tooltip indicar explicitamente o que está sendo medido. Quando nenhum sensor for legível
    sem root, retorna `null`.
- Em plataformas sem implementação nativa de telemetria (ex.: builds não-Linux), o comando compila e
  retorna campos indisponíveis (`null`) de forma degradada sem falhar.
- O estado de amostra anterior para cálculo de deltas fica em `SystemMonitorState` gerenciado pelo
  Tauri. Na primeira leitura (sem amostra anterior), métricas baseadas em delta retornam `null` ou
  `0` seguro sem picos artificiais nem panic.

### Preferências e apresentação na UI

- As preferências do System Monitor (`enabled`, toggles individuais para `cpu`, `ram`, `swap`,
  `gpu`, `network`, `storage`, `power`, e `intervalMs` dentre `1000`, `2000`, `5000`, `10000`) são
  persistidas em `localStorage` via hook reativo (`useSyncExternalStore` em
  `src/lib/hooks/system-monitor-preferences.ts`), com padrão: monitor ativado, todas as 7 métricas
  habilitadas e intervalo de `2000 ms`.
- O monitor só aparece no runtime desktop (`isTauriRuntime()`). Fora do desktop (preview web), o
  widget e a seção de Configurações correspondente não executam polling nem exibem erros.
- Quando `enabled` é `false` ou todas as 7 métricas estão desabilitadas, o polling IPC é
  interrompido (`enabled: false` no TanStack Query). O polling também não roda em segundo plano
  (`refetchIntervalInBackground: false`).
- Toda string visível (rótulos, tooltips, popover, seção em Configurações, busca em Configurações e
  estados indisponíveis) usa chaves em `src/locales/en/translation.json` e
  `src/locales/pt-BR/translation.json`, e todos os números/percentuais/taxas/watts são formatados
  com `Intl.NumberFormat` usando `i18n.resolvedLanguage`.
- Componentes respeitam os guardrails do repositório: apenas tokens semânticos de cor, sem
  `style={{...}}`, limite de 250 linhas por `.tsx` e cobertura de stories para componentes
  compartilhados.

## Edge cases

| #   | WHEN                                                                                | THE SYSTEM SHALL                                                                                                       |
| --- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| 1   | O aplicativo inicia no desktop sem preferências salvas                              | Exibir o System Monitor abaixo dos providers favoritos com as 7 métricas habilitadas e atualização a cada 2s.          |
| 2   | O usuário desativa métricas específicas no popover ou em Configurações              | Ocultar imediatamente apenas as métricas desativadas, refletindo a mesma seleção em ambas as superfícies e ao reabrir. |
| 3   | O usuário desativa o System Monitor ou desmarca todas as métricas                   | Ocultar o widget na sidebar e interromper completamente as chamadas IPC de polling.                                    |
| 4   | O usuário altera o intervalo de atualização (1s, 2s, 5s ou 10s)                     | Aplicar o novo `refetchInterval` imediatamente e persistir a escolha entre reinicializações.                           |
| 5   | Um sensor é indisponível ou sem permissão (ex.: sem bateria, sem GPU, `rapl` 0400)  | Exibir estado indisponível (`—` / rótulo traduzido) sem inventar `0%` ou `0 W` e manter demais métricas ativas.        |
| 6   | Apenas sensores parciais de energia são legíveis (ex.: `amdgpu` sem RAPL/bateria)   | Exibir o total dos sensores legíveis em watts e listar cada fonte ativa no tooltip da métrica de energia.              |
| 7   | `SwapTotal` é 0 no sistema                                                          | Tratar SWAP como indisponível/desativado sem erro de divisão por zero nem barra preenchida.                            |
| 8   | A primeira coleta ainda não possui amostra anterior para deltas (CPU, Network, I/O) | Retornar snapshot válido sem panic nem valores espúrios, preenchendo taxas/deltas na coleta seguinte.                  |
| 9   | A sidebar é recolhida (`state="collapsed"`)                                         | Compactar o System Monitor em um único botão/indicador dentro da largura da rail com tooltip das métricas ativas.      |
| 10  | A chamada IPC de coleta falha temporariamente                                       | Exibir indicação discreta de indisponibilidade sem quebrar a sidebar nem travar o app, tentando no próximo ciclo.      |
| 11  | A interface é executada fora do runtime desktop (preview web)                       | Não renderizar o widget desktop na sidebar e não disparar chamadas IPC.                                                |
| 12  | O idioma alterna entre `en` e `pt-BR`                                               | Atualizar rótulos, tooltips, popover, seção de Configurações e separadores decimais via `Intl.NumberFormat`.           |

## Out of scope

- Gráficos históricos/sparklines ou persistência de séries temporais (pode ser avaliado em spec
  futura no `docs/BACKLOG.md` caso haja demanda por análise de tendência).
- Monitoramento de máquinas remotas via SSH (esta spec cobre apenas o host desktop local).
- Seleção de partição/ponto de montagem customizado além de `/` ou seleção manual de placa de rede
  específica.
- Configuração de permissões root/udev para liberar `intel-rapl` no sistema operacional do usuário.
- Exibição do System Monitor no popover da bandeja do sistema (`tray.rs`).

## Open questions

Nenhuma para o escopo proposto (escolhas de configuração, estilo visual, Storage e Consumo de
energia definidas com o proprietário em 2026-12-15).

## Definition of Done

```bash
cargo test --workspace system_monitor                                 # exit 0 — casos 5–8: parsers Linux (/proc, sysfs, statvfs), deltas e sensores ausentes
bun run test:ts -- src/lib/hooks/system-monitor-preferences.test.ts   # exit 0 — casos 1–4: defaults, persistência e reatividade das preferências
bun run test:ts -- src/components/shell/SidebarSystemMonitor.test.tsx # exit 0 — casos 1–6, 9–12: renderização, popover, colapso, fallback, erro e i18n
bun run test:ts -- src/components/shell/AppPreferencesMenu.test.tsx   # exit 0 — casos 2–4, 11–12: seção System Monitor em Configurações e busca
bun run check:guards                                                  # exit 0 — guardrails de arquitetura, UI, tokens, tamanho e i18n
bun run check                                                         # exit 0 — Biome, tsc, cargo fmt e cargo clippy (-D warnings)
bun run test:e2e                                                      # exit 0 — regressão visual e acessibilidade (axe-core) em temas claro/escuro e en/pt-BR
python3 scripts/docs-check                                            # exit 0 — integridade CASA
```

## Human review

- Inspecionar o System Monitor no footer da sidebar (expandida e recolhida) nos temas claro e
  escuro, com e sem providers favoritos acima dele.
- Validar no desktop Linux real os valores de CPU, RAM, SWAP, GPU (`amdgpu`), Network, Storage e
  Consumo de energia (confirmando a listagem de fontes no tooltip).
- Conferir ergonomia do popover rápido e da seção correspondente no diálogo de Configurações.

## Verification

```text
(fill in on close)
```
