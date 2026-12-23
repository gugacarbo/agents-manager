---
status: accepted
date: 2026-12-01
builds-on: [ADR-0001, ADR-0004, ADR-0005, ADR-0006]
superseded-by: null
deciders: []
---

# Adotar modelo de snapshots de credenciais no diretório padrão do Claude Desktop

## Context and Problem

A estratégia anterior dividia o suporte a contas em perfis isolados da CLI do Claude Code
([ADR-0008](0008-isolar-a-autenticacao-do-claude-code-por-perfil.md)) e diretórios XDG isolados por
conta do Claude Desktop ([ADR-0009](0009-consultar-a-cota-da-conta-ativa-do-claude-desktop.md)).
Esse isolamento exigiu propostas adicionais para projetar preferências e MCPs entre perfis
([ADR-0010](0010-sincronizar-configuracoes-do-claude-desktop-por-projecao-explicita.md)) e importar
conversas entre contas
([ADR-0011](0011-importar-sessoes-do-claude-code-entre-perfis-do-desktop.md)), além de bloquear a
leitura de cotas quando o Claude Desktop estava em execução.

Operar múltiplos diretórios XDG independentes duplica caches, exige fechamento manual do cliente
antes de consultar cotas e cria divergência contínua de preferências, servidores MCP e histórico de
sessões. A arquitetura de referência do `claude-account-switcher` demonstra que manter uma única
instalação padrão em `~/.config/Claude` e alternar apenas snapshots privados de credenciais e
cookies elimina a fragmentação de configurações e simplifica troca, monitoramento e continuidade de
sessões.

## Decision Drivers

- Compartilhar automaticamente preferências de interface, configurações de MCPs e caches do Claude
  Desktop sem duplicar diretórios XDG nem manter projeções explícitas de configuração.
- Isolar somente os artefatos mínimos de autenticação por conta sob armazenamento XDG privado com
  permissões restritas (`0o700`/`0o600`) e bloqueio explícito via `is_private_path`.
- Permitir troca automática e segura de contas com fechamento e relançamento do Claude Desktop,
  espera de persistência de cookies do Chromium e backup rotacionado com rollback em falha.
- Consultar cotas via OAuth de forma não bloqueante enquanto o Claude Desktop permanece aberto.
- Preservar continuidade de `claude-code-sessions`, `spaces.json` e descoberta de chats via OpenSSH
  entre trocas de conta.

## Considered Options

### Option 1 — Manter perfis XDG isolados para o Desktop e projeção explícita de configurações

**Pros:** Separa todo o estado de runtime do Desktop por conta sem encerrar e relançar o cliente na
troca de diretório.

**Cons:** Fragmenta MCPs, preferências e caches em diretórios separados, depende de projeção manual
de campos (`ADR-0010`) e importação complexa entre diretórios (`ADR-0011`), e mantém dois modelos
distintos para CLI (`ADR-0008`) e Desktop (`ADR-0009`).

### Option 2 — Adotar o modelo de snapshots de credenciais e cookies no diretório padrão (`~/.config/Claude`)

**Pros:** Unifica o gerenciamento em torno de `~/.config/Claude`, compartilha MCPs e preferências
naturalmente, permite ler cotas enquanto o Desktop está em execução, automatiza o fechamento e
relançamento do cliente com rollback seguro e sincroniza sessões, spaces e chats SSH na troca.

**Cons:** Exige encerrar e relançar o Claude Desktop durante a troca de conta, adição de conta ou
importação de chats, além de depender da estrutura de chaves OAuth em `config.json` e dos arquivos
de cookies do Chromium.

### Option 3 — Invocar um binário externo do `claude-account-switcher`

**Pros:** Reaproveita o executável externo sem portar lógica de processo e snapshots para Rust.

**Cons:** Introduz dependência operacional externa fora do workspace Rust, duplica armazenamento XDG
e impede integração direta com a fronteira `tauri-specta`, transporte OpenSSH e `is_private_path`.

## Decision

Adotar no crate `crates/claude-accounts` (`agents-manager-claude-accounts`) a arquitetura de
snapshots de credenciais e cookies inspirada no `claude-account-switcher`, operando sobre o
diretório padrão `~/.config/Claude` (`ClaudeDesktopDir`) e substituindo os perfis isolados da CLI
(`ADR-0008`), os perfis XDG isolados do Desktop (`ADR-0009`), a projeção de preferências
(`ADR-0010`) e a importação entre perfis isolados (`ADR-0011`).

O backend mantém sob armazenamento XDG privado (`STORE_NAME = "claude-desktop-switcher"`, diretórios
`0o700` e arquivos `0o600`, protegidos por `is_private_path` inclusive contra symlinks) apenas os
snapshots por conta contendo as chaves de autenticação de `config.json` (`oauth:tokenCache`,
`oauth:tokenCacheV2`, `lastKnownAccountUuid`) e os arquivos de sessão web (`Cookies` e
`Cookies-journal`). Mutações são serializadas por lock de arquivo (`operation.lock`) e precedidas
por espera de commit de cookies do Chromium, encerramento controlado do processo (`SIGTERM` ->
`SIGKILL`), backup rotacionado (até 10 cópias) com rollback automático em erro e relançamento
desacoplado sem `unsafe` preservando flags persistentes (`desktop_restart_command`). A leitura de
perfil e cotas (`/api/oauth/profile`, `/api/oauth/usage`) ocorre sem bloquear o Desktop em execução,
e cada troca ou importação sincroniza `claude-code-sessions`, `spaces.json` e chats descobertos via
OpenSSH não interativo (`ADR-0006`).

## Consequences

- **Positivas:** Preferências e servidores MCP passam a ser compartilhados nativamente em
  `~/.config/Claude` (tornando `ADR-0010` e `SPEC-0010` obsoletos); contas e cotas são unificadas em
  um único fluxo com leitura não bloqueante; sessões locais, spaces e chats SSH permanecem
  acessíveis após a troca de conta; o rollback automático protege a troca do login. Sessões, spaces
  e chats SSH são sincronizados depois, em melhor esforço: uma falha neles é informada e não desfaz
  a troca (SPEC-0011).
- **Negativas:** Trocar de conta, iniciar novo login ou importar chats requer reiniciar o Claude
  Desktop; alterações futuras nos formatos internos do Desktop (`config.json`, `Cookies`,
  `claude-code-sessions`, `spaces.json`) ou nos endpoints OAuth exigem atualização dos módulos de
  `crates/claude-accounts`.
- **Obrigatório:** Preservar a ordem das chaves e todas as entradas não autenticadas de
  `config.json` durante gravações; proteger o diretório `claude-desktop-switcher` via
  `is_private_path` contra leitura ou backup pelo editor/biblioteca; retornar apenas DTOs e erros
  estruturados sem tokens, cookies, segredos descriptografados ou saída bruta de SSH.
- **Proibido:** Modificar chaves de autenticação ou cookies em `~/.config/Claude` com o Desktop em
  execução; persistir tokens OAuth descriptografados em `state.json` ou logs; usar `unsafe` para
  relançamento de processos.

## Confirmation

```bash
cargo test -p agents-manager-claude-accounts && cargo clippy -p agents-manager-claude-accounts --all-targets -- -D warnings && python3 scripts/docs-check
```

## Notes

- Substitui `ADR-0008`, `ADR-0009` e `ADR-0011`, e torna `ADR-0010` depreciada.
- Especificação de comportamento associado:
  [SPEC-0011](../specs/0011-alternar-contas-monitorar-cotas-e-importar-sessoes-do-claude-desktop-no-diretorio-padrao.md).
