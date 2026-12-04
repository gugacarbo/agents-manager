---
status: accepted
date: 2026-12-04
builds-on: [ADR-0001, ADR-0003, ADR-0005]
superseded-by: null
deciders: []
---

# Descobrir aliases OpenSSH

## Context and Problem

O formulário SSH precisa sugerir aliases existentes sem exigir que o usuário os memorize. A ADR-0006
proíbe interpretar a configuração OpenSSH, embora continue válida sua fronteira de transporte e
autenticação.

## Decision Drivers

- Oferecer sugestões sem substituir a resolução de conexão pelo OpenSSH.
- Não executar diretivas da configuração nem modificar seus arquivos.
- Isolar leitura local no backend e permitir entrada manual quando a descoberta falhar.

## Considered Options

### Option 1 — Ler diretivas Host e Include para sugestões

**Pros:** lista aliases explícitos e pode incluir arquivos referenciados. **Cons:** exige leitura
limitada de sintaxe e as sugestões não garantem conexão ou resolução efetiva.

### Option 2 — Manter apenas entrada manual

**Pros:** não interpreta arquivos. **Cons:** exige conhecimento prévio dos aliases.

## Decision

Permitir no backend a leitura somente de diretivas `Host` e `Include` para sugerir nomes literais,
sem executar comandos ou interpretar o restante da configuração. A descoberta é informativa: o
cliente OpenSSH continua responsável por resolução, autenticação e verificação de identidade. A
fronteira Rust/IPC e as demais decisões da ADR-0006 permanecem vigentes; esta ADR substitui somente
a proibição de interpretar o formato para esse fim restrito.

## Consequences

- Arquivos de configuração permanecem inalterados; apenas nomes de aliases são enviados ao WebView.
- Padrões curingas e negativos não são sugestões; nomes manuais continuam permitidos.
- Falhas de leitura são exibidas sem impedir entrada manual.

## Confirmation

```bash
cargo test -p agents-manager-remote --test ssh_aliases
bun run test:ts src/features/environments/EnvironmentSwitcher.test.tsx
```
