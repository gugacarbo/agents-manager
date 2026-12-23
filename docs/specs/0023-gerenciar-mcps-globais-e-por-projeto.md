---
status: draft # draft | accepted | implemented | deprecated
date: 2026-12-23
builds-on: [] # foundational ADRs. A spec CONSUMES decisions; it does not redefine them.
# prettier-ignore
implemented-by: [crates/core/src/library/mcp_translate.rs, crates/core/src/structured.rs, crates/core/src/server_entry.rs, crates/core/src/projects.rs, crates/adapters/src/claude_code.rs, crates/adapters/src/codex.rs, crates/adapters/src/antigravity.rs, src-tauri/src/commands/library.rs, src/features/mcps/McpsPage.tsx, src/features/mcps/ProjectMcps.tsx, src/features/mcps/mcp-deny.ts, src/features/mcps/project-mcp-plan.ts, src/features/mcps/mcp-save-files.ts]
# design-ref: <url-or-path> # UI feature: NON-normative design reference (ADR-0014).
#                             Code+snapshots win on divergence; aesthetic review is human.
---

# Gerenciar MCPs globais e por projeto

> Convenções compartilhadas (envelope de erro, autorização, acesso a dados):
> `docs/context/CONVENTIONS.md`. Esta spec não as repete; desvia somente quando necessário.

## Goal

Permitir que o usuário veja, crie, edite, ative, desative, remova e sincronize servidores MCP em
três escopos (global, por projeto e biblioteca compartilhada) para Claude Code, Codex e Antigravity,
sem editar à mão os arquivos de cada agente.

## Flow

1. Abra **MCPs**. O catálogo une os servidores encontrados nos arquivos globais dos agentes, nos
   projetos registrados e na biblioteca. Uma aba por agente restringe o catálogo e o editor a ele.
2. Selecione um servidor e ajuste a seção global: um interruptor por agente instalado liga ou
   desliga o servidor naquele arquivo. O botão do cabeçalho liga ou desliga todos os agentes.
3. Salve. O app mostra a prévia do conteúdo proposto, valida nome, comando, URL e variáveis e grava
   apenas os arquivos que mudaram. Um aviso aparece quando a gravação substituiria uma definição
   diferente naquele arquivo.
4. Em **Projetos**, escolha um projeto registrado. O interruptor do projeto aplica a mudança a todos
   os agentes; o de cada agente, somente ao agente selecionado. Remoções exigem revisão do arquivo
   afetado antes da gravação.
5. Quando o servidor precisa valer em outras máquinas ou projetos, copie a definição para a
   biblioteca e sincronize pela tela de sincronização (SPEC-0003).

## Contract

- Arquivos de MCP por escopo:
  - Claude Code: global em `~/.claude.json` (`mcpServers`); projeto em `.mcp.json` na raiz.
  - Codex: global em `~/.codex/config.toml`; projeto em `.codex/config.toml` na raiz.
  - Antigravity: global em `~/.gemini/config/mcp_config.json`; projeto em `.agents/mcp_config.json`.
- Desativação por agente:
  - Codex grava `enabled = false` no servidor.
  - Antigravity grava `disabled: true` e remove `enabled`.
  - Claude Code ignora `enabled`/`disabled` nos seus arquivos de MCP. Desativar exige a entrada no
    `deniedMcpServers` de `settings.json` (global) ou `settings.local.json` (projeto). Sem essa
    entrada disponível, o projeto trata a desativação como remoção do arquivo do agente.
- A definição do servidor é preservada ao desativá-lo: campos de conexão, cabeçalhos e variáveis
  continuam no arquivo, exceto a chave de estado do agente.
- Edições são estruturadas: comentários TOML e campos desconhecidos fora do servidor editado são
  preservados; a prévia usa o SHA-256 do arquivo lido e é recusada quando ele mudou no disco.
- Traduções entre agentes (`mcp_translate.rs`) mantêm `type` e cabeçalhos ao levar um servidor HTTP
  de Codex para Claude e não levam `env` nem cabeçalhos para um servidor HTTP do Codex. Trocar o
  transporte substitui somente os campos de conexão do outro transporte.
- A biblioteca guarda a definição canônica do servidor. Uma cópia de agente que diverge da
  biblioteca aparece como desatualizada, não como sincronizada.
- Caminhos de projeto são normalizados; a raiz não pode ser a pasta pessoal nem se sobrepor a outro
  projeto registrado. Remover um projeto do registro não altera os arquivos dele.
- Ao salvar na biblioteca de um host SSH, o salvamento padrão envia `confirmLiteralSecrets: false`,
  ou seja, não confirma segredos literais.

## Edge cases

| #   | WHEN                                                                           | THE SYSTEM SHALL                                                                                                                                                                                                                                                                                                                                                                                                        |
| --- | ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | O usuário salva um servidor novo na visão global                               | Acrescentar o servidor a todos os arquivos globais dos agentes instalados. Teste: `creates a new server and appends it to every global destination`.                                                                                                                                                                                                                                                                    |
| 2   | O interruptor de um agente é desligado e o servidor existe no arquivo dele     | Remover o servidor apenas daquele arquivo e manter a biblioteca enquanto outro agente ainda o usar. Testes: `removes a server from one agent's file when its switch is off`, `keeps a server in the library before its last agent drops it`.                                                                                                                                                                            |
| 3   | Um servidor é desativado no Codex ou no Antigravity                            | Gravar a chave de estado do agente e manter a definição. Testes: `antigravity_servers_use_the_disabled_flag`, `keeps the last definition when an agent tab turns it off`.                                                                                                                                                                                                                                               |
| 4   | Um servidor é desativado no Claude Code                                        | Incluir o nome em `deniedMcpServers` e remover `enabled` do arquivo do Claude. Testes: `claude_code_servers_drop_the_ignored_enabled_flag`, `enables Claude Code by clearing its deny list entry`.                                                                                                                                                                                                                      |
| 5   | `settings.json` não pode ser lido ou `deniedMcpServers` tem formato inesperado | Não apresentar os servidores como ativos; mostrar o erro do arquivo. Testes: `surfaces an unreadable settings.json instead of treating servers as enabled`, `surfaces a deny list with an unexpected shape`.                                                                                                                                                                                                            |
| 6   | Um projeto desativa um servidor para um agente sem desativação nativa          | Abrir uma confirmação de remoção do arquivo do agente, com cópia salva na biblioteca, e não remover nada sem ela. Testes: `offers a choice when native disabling is unavailable`, `marks non-native disabling as removal and leaves inactive entries alone`.                                                                                                                                                            |
| 7   | A remoção de um servidor no projeto afetaria arquivos                          | Exigir revisão do arquivo afetado antes de gravar. Testes: `reviews removals before disabling for all agents`, `removes only after reviewing the affected file`.                                                                                                                                                                                                                                                        |
| 8   | O arquivo mudou no disco depois da leitura                                     | Recusar a gravação com o SHA-256 esperado diferente. Teste: `preview_rejects_stale_expected_sha256`.                                                                                                                                                                                                                                                                                                                    |
| 9   | A biblioteca recusa a gravação                                                 | Não alterar nenhum arquivo de agente e informar a falha. Teste: `does not touch the agent files when the library refuses`.                                                                                                                                                                                                                                                                                              |
| 10  | Um salvamento grava alguns destinos e falha em outro                           | Informar quais destinos foram salvos e quais falharam. Teste: `reports which destinations were saved when a later one fails`.                                                                                                                                                                                                                                                                                           |
| 11  | O transporte muda de HTTP para stdio, ou o inverso                             | Substituir os campos de conexão do transporte anterior e manter as configurações do agente de destino. Testes: `switching_transport_removes_incompatible_connection_fields`, `transport_change_replaces_connection_fields_and_keeps_target_settings`.                                                                                                                                                                   |
| 12  | Comando vazio, nome inválido ou variável de ambiente duplicada                 | Bloquear o salvamento e focar o campo com erro. Testes: `mcp_validation_rejects_empty_command_and_duplicate_env`, `focuses the invalid environment key after a failed save`.                                                                                                                                                                                                                                            |
| 13  | Há alterações não salvas e o usuário troca de servidor ou de aba               | Pedir confirmação antes de descartar. Teste: `asks before discarding unsaved edits`.                                                                                                                                                                                                                                                                                                                                    |
| 14  | Um servidor só existe na biblioteca                                            | Listá-lo no catálogo e permitir reativá-lo ou editá-lo. Testes: `lists a server only the library has and turns it back on`, `edits a server that only the library has`.                                                                                                                                                                                                                                                 |
| 15  | Uma cópia de agente diverge da biblioteca                                      | Marcá-la como desatualizada, não como sincronizada. Teste: `editing_the_item_marks_a_copy_as_outdated_not_in_sync`.                                                                                                                                                                                                                                                                                                     |
| 16  | A raiz de projeto é a pasta pessoal ou se sobrepõe a outro projeto             | Recusar o registro. Teste: `registry_rejects_home_relative_and_overlapping_roots`.                                                                                                                                                                                                                                                                                                                                      |
| 17  | Um arquivo de agente tem comentários ou campos desconhecidos                   | Preservá-los ao editar outro campo. Testes: `toml_retains_comments_inside_env_when_editing_another_field`, `json_preview_preserves_unknown_fields`.                                                                                                                                                                                                                                                                     |
| 18  | O alvo é uma biblioteca em host SSH e o servidor contém segredo literal        | Enviar a gravação com `confirmLiteralSecrets: false` por padrão. Teste: `does not confirm literal secrets for a library on an SSH host`.                                                                                                                                                                                                                                                                                |
| 19  | Um servidor é desativado no Claude Code dentro de um projeto                   | Gravar o nome em `.claude/settings.local.json`, sem acrescentar nada ao `settings.json` compartilhado. Um nome já negado no `settings.json` aparece desativado e só sai dele quando o usuário reativa o servidor. Testes: `turns project servers off in settings.local.json and still reads the shared file`, `is not repeated in the local settings file`, `releases a server it denies when the server is turned on`. |

## Out of scope

- Editar filtros de ferramentas individuais (`enabled_tools`, `disabled_tools`) pela interface; o
  app preserva essas chaves quando existem. Acompanhar em docs/BACKLOG.md.
- Iniciar, testar ou autenticar um servidor MCP. Quando a meta for verificar a conexão, abrir uma
  spec própria.
- Gerenciar MCPs de Antigravity em projetos além de `.agents/mcp_config.json`.

## Open questions

Nenhuma para o escopo descrito.

## Definition of Done

```bash
cargo test -p agents-manager-core --test mcp_translate --test codex_mcp --test sync_status --test projects_structured # exit 0 — casos 2, 3, 4, 8, 11, 12, 15, 16, 17
cargo test -p agents-manager-adapters --test sync_targets                                                             # exit 0 — destinos nativos por agente e escopo
bun run test:ts src/features/mcps src/features/library                                                                # exit 0 — casos 1–7, 9, 10, 13, 14, 18
bun run check                                                                                                         # exit 0 — análise estática e tipos
bun run check:guards                                                                                                  # exit 0 — guardrails de arquitetura e interface
python3 scripts/docs-check                                                                                            # exit 0 — integridade CASA
```

## Human review

- Conferir, no desktop, que um servidor desligado no Claude Code some do agente sem apagar a
  definição da biblioteca.
- Conferir a aba de cada agente e a revisão de remoção em um projeto registrado.

## Verification

```text
(fill in on close)
```
