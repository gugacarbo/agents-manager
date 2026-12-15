---
status: accepted
date: 2026-12-15
builds-on: [ADR-0001, ADR-0005]
superseded-by: null
deciders: [gugacarbo]
---

# Persistir histórico de telemetria do sistema em SQLite embarcado

## Context and Problem

A `SPEC-0021` introduziu o System Monitor em tempo real na sidebar desktop, coletando CPU, RAM,
SWAP, GPU, Network, Storage e consumo de energia em memória sem histórico. Agora o usuário quer
armazenar continuamente as leituras do monitor e visualizá-las em gráficos de séries temporais
(`15m`, `1h`, `6h`, `24h`, `7d`).

A `ADR-0005` definiu arquivos locais em diretórios XDG para projetos, biblioteca compartilhada,
preferências e backups rotacionados — justamente por serem pequenos, versionáveis em Git e prontos
para symlinks — e registrou explicitamente que um histórico estruturado futuro exigiria avaliar
SQLite em nova ADR. Em amostragem contínua (ex.: 1 amostra a cada 2–5s durante 7 dias = 120k–300k
registros), arquivos JSON/JSONL exigiriam leitura linear para filtros por janela, agregação manual e
compactação frágil sob escrita concorrente.

## Decision Drivers

- Execução 100% local e embarcada, sem servidor de banco ou daemon externo.
- Gravação contínua leve em segundo plano enquanto o aplicativo roda (inclusive minimizado na
  bandeja), sem bloquear leituras de gráficos na interface.
- Consultas rápidas por intervalo de tempo com agregação/downsampling no backend para janelas longas
  (`24h`, `7d`).
- Retenção limitada com expurgo automático e limpeza explícita pelo usuário, mantendo o restante do
  estado do app nos arquivos XDG da `ADR-0005`.
- Conformidade com `unsafe_code = "forbid"` no workspace Rust e build reproduzível em Linux/macOS.

## Considered Options

### Option 1 — Arquivos JSONL rotacionados sob XDG `data_dir()` (menor mudança)

**Pros:** Zero nova dependência de crate; mantém 100% de arquivos planos sob XDG.

**Cons:** Consultas por janela (`6h`, `24h`, `7d`) exigem varredura linear e parsing repetido de
dezenas de milhares de linhas; expurgo de registros antigos exige reescrita de arquivos inteiros;
risco de contenção ou linhas truncadas entre gravador em background e leitor IPC.

### Option 2 — SQLite embarcado (`rusqlite` com feature `bundled`) exclusivo para telemetria em `data_dir()/system-monitor.db`

**Pros:** Banco local único em modo WAL (`journal_mode = WAL`, `synchronous = NORMAL`) permitindo
leituras concorrentes sem travar o gravador; índice primário por `timestamp_ms` para consultas e
agregação em milissegundos; `DELETE` + retenção configurável triviais; `bundled` evita dependência
de `libsqlite3-dev` no sistema e garante comportamento idêntico em Linux e macOS; não altera nem
substitui os arquivos XDG da `ADR-0005` para configurações, projetos ou biblioteca.

**Cons:** Adiciona a crate `rusqlite` (`bundled`) em `src-tauri` e aumenta o tempo de compilação
inicial do SQLite em C (compilado apenas uma vez em cache do Cargo).

### Option 3 — Banco de séries temporais externo (Prometheus / InfluxDB)

**Pros:** Ferramental maduro de séries temporais.

**Cons:** Viola o princípio local-first sem serviços externos definido na `ADR-0005` e em
`AGENTS.md`.

## Decision

Adotar **SQLite embarcado (`rusqlite` com feature `bundled`)** em `src-tauri`, gravando o histórico
do System Monitor em `<XDG data_dir>/agents-manager/system-monitor.db` em modo WAL, exclusivamente
para séries temporais de telemetria e metadados de retenção. Todo o restante do estado do aplicativo
(projetos, biblioteca compartilhada, preferências e backups) permanece nos arquivos XDG definidos
pela `ADR-0005`.

## Consequences

- **Positivas:** Consultas por período (`15m` a `7d`) e agregação por bucket rápidas e previsíveis;
  expurgo automático por retenção e limpeza manual seguros; nenhuma dependência externa de runtime.
- **Negativas:** Nova dependência `rusqlite` (`bundled`) em `src-tauri/Cargo.toml` (primeiro build
  Rust compila a biblioteca C embarcada).
- **Obrigatório:** O banco SQLite deve viver em `data_dir()` XDG (nunca em repositórios do usuário
  ou pastas nativas de agentes), operar em modo WAL, aplicar política de retenção configurável e
  manter `unsafe_code = "forbid"` em todo código Rust do workspace.
- **Proibido:** Migrar projetos, biblioteca compartilhada, preferências ou backups para SQLite sem
  nova decisão explícita.

## Confirmation

```bash
rg -n "rusqlite" src-tauri/Cargo.toml && cargo test --workspace system_monitor
```
