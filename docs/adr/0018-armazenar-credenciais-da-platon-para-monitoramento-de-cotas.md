---
status: accepted
date: 2026-12-04
builds-on: [ADR-0001]
superseded-by: null
deciders: []
---

# Armazenar credenciais da Platon para monitoramento de cotas

## Context and Problem

As consultas de consumo da Platon usam uma chave de API. O cadastro aceita uma variável de ambiente
ou uma chave digitada. A configuração do app precisa identificar a origem sem guardar o segredo.

## Decision Drivers

- Preservar a fronteira IPC tipada e limitar a exposição da chave ao cadastro e ao backend.
- Permitir referências a credenciais rotacionadas fora do app e cadastro pelo desktop Linux.
- Recuperar falhas entre o cofre e o armazenamento local sem exibir uma conta incompleta.

## Considered Options

### Apenas variável de ambiente

Evita gravação de segredos. Exige configurar o ambiente do processo e não atende ao cadastro por
colagem.

### Variável de ambiente ou Secret Service

Atende aos dois fluxos e reutiliza o cofre da sessão Linux. A colagem depende do cofre disponível.

## Decision

Persistir apenas os metadados no diretório de dados do app. O backend resolve a variável a cada uso
ou consulta o Secret Service da sessão pelo identificador local da conta. A chave colada entra no
cofre depois da validação remota. Se a gravação dos metadados falhar, o backend tenta compensar
removendo a entrada criada. A remoção local trata falhas do cofre como recuperáveis.

## Consequences

A chave segue apenas para o host HTTPS fixo da Platon e não aparece em DTOs de saída, logs,
argumentos de processos ou arquivos JSON. A disponibilidade do Secret Service afeta apenas o
cadastro e uso de chaves coladas. A remoção local não revoga a chave na Platon.

## Confirmation

```bash
cargo test -p agents-manager platon # exit 0
```
