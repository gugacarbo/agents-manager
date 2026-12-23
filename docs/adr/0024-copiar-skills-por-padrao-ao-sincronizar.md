---
status: proposed
date: 2026-12-23
builds-on: [ADR-0002]
superseded-by: null
deciders: [gugacarbo]
---

# Copiar Skills por padrão ao sincronizar

## Context and Problem

A ADR-0002 diz que Skills usam symlink, com cópia como alternativa. O app faz o contrário: a
SPEC-0003 copia por padrão e só cria symlink quando o usuário escolhe, destino por destino. As duas
fontes se contradizem.

## Decision Drivers

- Usar a mesma regra em destinos locais e SSH, onde um symlink para a biblioteca local não funciona.
- Não deixar o agente alterar a biblioteca ao editar a própria Skill.
- Manter a escolha do usuário explícita.

## Considered Options

### Option 1 — Symlink por padrão, com cópia como alternativa

**Pros:** Uma edição na biblioteca chega ao agente na hora. **Cons:** Uma edição feita pelo agente
altera a biblioteca e todos os outros destinos, e a regra não vale para SSH.

### Option 2 — Cópia por padrão, symlink por escolha explícita

**Pros:** Cada destino fica isolado, com diff antes de cada mudança, e a regra é igual em SSH.
**Cons:** Uma edição na biblioteca só chega ao agente em uma nova sincronização.

## Decision

Adotar a Option 2, que já é o comportamento do app. Esta decisão substitui a parte da ADR-0002 que
trata de Skills. MCPs e Settings seguem a ADR-0002, e Regras seguem a ADR-0023.

## Consequences

- **Positivas:** Biblioteca e agentes só mudam por uma ação do usuário, com prévia.
- **Negativas:** Skills copiadas ficam desatualizadas até a próxima sincronização.
- **Proibido:** Trocar um symlink escolhido por cópia, ou o contrário, sem avisar o usuário.

## Confirmation

```bash
cargo test -p agents-manager-core --test library
```
