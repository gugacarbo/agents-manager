---
status: accepted
date: 2026-12-23
builds-on: [ADR-0002]
superseded-by: null
deciders: [gugacarbo]
---

# Sincronizar regras como blocos marcados no arquivo do agente

## Context and Problem

A ADR-0002 sincroniza Skills e Regras por symlink, com cópia como alternativa. Skills são diretórios
próprios, mas uma Regra vai para um arquivo único por agente (`CLAUDE.md` ou `AGENTS.md`). Com
symlink ou cópia, sincronizar uma Regra troca o arquivo inteiro: o texto que o usuário escreveu ali
sai do arquivo, e duas Regras não podem ir para o mesmo agente.

## Decision Drivers

- Preservar o texto que o usuário mantém em `CLAUDE.md` e `AGENTS.md`.
- Permitir várias Regras da biblioteca no mesmo arquivo.
- Remover ou atualizar uma Regra sem tocar no resto.

## Considered Options

### Option 1 — Manter o arquivo inteiro (symlink ou cópia) e só avisar na prévia

**Pros:** Menor mudança. **Cons:** O texto do usuário continua sendo substituído, e só cabe uma
Regra por arquivo.

### Option 2 — Um bloco marcado por Regra dentro do arquivo

**Pros:** Preserva o restante do arquivo, aceita várias Regras e permite atualizar e remover cada
uma. **Cons:** Os marcadores ficam visíveis no arquivo, e uma mudança na biblioteca só chega ao
agente em uma nova sincronização.

## Decision

Adotar a Option 2. Cada Regra é gravada entre dois comentários com o id do item, e o app só altera o
que está entre eles. Esta decisão substitui a parte da ADR-0002 que trata de Regras. Skills, MCPs e
Settings seguem a ADR-0002.

## Consequences

- **Positivas:** O texto do usuário e as outras Regras ficam intactos ao sincronizar, desvincular ou
  excluir.
- **Negativas:** Uma Regra editada na biblioteca fica desatualizada no agente até a próxima
  sincronização. Symlinks criados por versões anteriores continuam valendo até lá.
- **Proibido:** Gravar através de um symlink criado pelo usuário ou alterar um arquivo cujos
  marcadores estejam incompletos ou duplicados.

## Confirmation

```bash
cargo test -p agents-manager-core --test rule_blocks
```
