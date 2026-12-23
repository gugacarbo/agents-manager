# Backlog — agents-manager

Pending items and numbering reservations (STANDARD §5, ADR-0002, ADR-0013). Reserve with
`scripts/docs-reserve adr|spec "title"` — any line outside the table format is flagged explicitly,
never ignored in silence.

## ADR Reservations

| NNNN | title                                                | date       | status |
| ---- | ---------------------------------------------------- | ---------- | ------ |
| 0001 | tauri-v2-rust-workspace-and-specta-ipc               | 2026-11-26 | in use |
| 0002 | hybrid-in-place-and-shared-library-model             | 2026-11-26 | in use |
| 0003 | extensible-agent-adapter-architecture                | 2026-11-26 | in use |
| 0004 | safe-surgical-writes-conflict-detection-and-secrets  | 2026-11-26 | in use |
| 0005 | xdg-file-storage-library-layout-and-backup-retention | 2026-11-26 | in use |
| 0006 | Usar OpenSSH no backend desktop para ambientes remotos | 2026-11-27 | in use |
| 0007 | Separar a escrita remota segura da persistência local | 2026-11-27 | in use |
| 0008 | Isolar a autenticacao do Claude Code por perfil | 2026-11-27 | in use |
| 0009 | Consultar a cota da conta ativa do Claude Desktop | 2026-11-27 | in use |
| 0010 | Sincronizar configurações do Claude Desktop por projeção explícita | 2026-11-27 | in use |
| 0011 | Importar sessões do Claude Code entre perfis do Desktop | 2026-11-27 | in use |
| 0012 | separar-infraestrutura-ssh-e-contas-claude-em-crates-dedicados | 2026-11-27 | in use |
| 0013 | Adotar modelo de snapshots de credenciais no diretório padrão do Claude Desktop | 2026-12-01 | in use |
| 0014 | Posicionar popover da bandeja no GNOME Wayland via extensão | 2026-12-02 | in use |
| 0015 | Integrar contas do Codex pelo App Server com perfis isolados | 2026-12-03 | in use |
| 0017 | Descobrir aliases OpenSSH | 2026-12-04 | in use |
| 0018 | Armazenar credenciais da Platon para monitoramento de cotas | 2026-12-04 | in use |
| 0019 | Armazenar coding plans em cofre SSH criptografado sem clone local | 2026-12-10 | in use |
| 0020 | Adotar i18next com catálogos empacotados para a interface React | 2026-12-10 | in use |
| 0021 | Persistir historico de telemetria do sistema em SQLite embarcado | 2026-12-15 | in use |
| 0022 | Ler cotas Meta por endpoint sem contrato público | 2026-12-23 | in use |
| 0023 | Sincronizar regras como blocos marcados no arquivo do agente | 2026-12-23 | in use |
| 0024 | Copiar Skills por padrão ao sincronizar | 2026-12-23 | in use |

## Spec Reservations

| NNNN | title | date | status |
|---|---|---|---|
| 0001 | global-agent-config-inspection-and-safe-editing | 2026-11-26 | in use |
| 0002 | project-scope-and-structured-config-editors | 2026-11-26 | in use |
| 0003 | shared-library-and-agent-sync | 2026-11-26 | in use |
| 0004 | Cadastrar e inspecionar ambientes SSH | 2026-11-27 | in use |
| 0005 | Editar configurações globais de agentes via SSH | 2026-11-27 | in use |
| 0006 | Cadastrar contas do Claude Code em perfis isolados | 2026-11-27 | in use |
| 0007 | Monitorar cotas por conta do Claude Code | 2026-11-27 | in use |
| 0008 | Trocar contas do Claude Desktop por perfil isolado | 2026-11-27 | in use |
| 0009 | Importar conversas locais e SSH ao trocar contas do Claude Desktop | 2026-11-27 | in use |
| 0010 | Aplicar preferências de interface e MCPs entre perfis do Claude Desktop | 2026-11-27 | in use |
| 0011 | Alternar contas, monitorar cotas e importar sessões do Claude Desktop no diretório padrão | 2026-12-01 | in use |
| 0012 | importar-configuracoes-de-agentes-para-biblioteca | 2026-12-02 | in use |
| 0013 | Cadastrar e monitorar cotas de contas do Codex | 2026-12-03 | in use |
| 0014 | Diálogo de configurações do app | 2026-12-03 | in use |
| 0015 | Preferência de exibição de cotas | 2026-12-03 | in use |
| 0016 | Centralizar contas de coding plans | 2026-12-03 | in use |
| 0017 | Monitorar consumo e limites da Platon em Coding plans | 2026-12-04 | in use |
| 0019 | Configurar fonte SSH para coding plans sem clone local | 2026-12-10 | in use |
| 0020 | Internacionalizar a interface React com inglês e português brasileiro | 2026-12-10 | in use |
| 0021 | Monitor de sistema configuravel no footer da sidebar | 2026-12-15 | in use |
| 0022 | Historico em SQLite e visualizacao em graficos do System Monitor | 2026-12-15 | in use |
| 0023 | Gerenciar MCPs globais e por projeto | 2026-12-23 | in use |
| 0024 | Catálogo de modelos de IA | 2026-12-23 | in use |
| 0025 | Contas OpenRouter | 2026-12-23 | in use |
