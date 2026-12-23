---
status: proposed # proposed | accepted | deprecated | superseded
date: 2026-12-23
builds-on: [] # upstream ADRs: ADR-NNNN or repo:ADR-NNNN
superseded-by: null # scalar; set on the old ADR in the commit that accepts the new one
deciders: []
---

# Ler cotas Meta por endpoint sem contrato público

## Context and Problem

A assinatura Muse Code da Meta tem janelas de uso de 5 horas e semanal. A Meta não publica endpoint
de uso para chaves pay-as-you-go: a chave só é validada em `GET /v1/models`, e o cartão mostra um
link para o dashboard (SPEC-0018). Para a assinatura, o app lê as janelas de
`POST https://api.meta.ai/muse-code/key`, com o token OAuth do próprio login
(`src-tauri/src/meta_accounts.rs`, constante `KEY_PATH`). Esse endpoint não tem contrato público,
pode mudar sem aviso e tem limite de taxa.

O problema observado é que o monitoramento de cotas Meta depende de um endpoint que a Meta não
documenta. Quando ele muda, a janela some ou a leitura falha; sem uma decisão registrada, não fica
claro por que o app consulta esse endpoint nem quais limites o protegem.

## Decision Drivers

- Mostrar a janela de 5 horas e a semanal, que são a informação útil do plano para o usuário.
- Não expor o token OAuth fora do Secret Service e não aceitar hosts além dos fixos da Meta.
- Evitar consumo excessivo do endpoint e não criar falsas leituras quando a resposta mudar.
- Respeitar os termos de uso da Meta, cuja aplicação ao caso ainda não foi revisada.

## Considered Options

### Option 1 — Não ler cotas da assinatura; mostrar só o estado e o link do dashboard

Mesmo tratamento dado às chaves pay-as-you-go.

**Pros:** Não depende de endpoint sem contrato; nenhum risco de uso indevido do endpoint.

**Cons:** O usuário perde a leitura de 5 horas e semanal, que é o principal valor do monitor para
assinantes.

### Option 2 — Ler o endpoint com limites e tratar ausência de dados como indisponível

Chamar `POST /muse-code/key` com o token OAuth, no máximo a cada 5 minutos por conta, reutilizar a
última resposta ou o último erro dentro desse intervalo, ignorar campos desconhecidos e exibir
indisponibilidade quando uma janela faltar.

**Pros:** Entrega a informação útil; os limites reduzem chamadas; falhas não viram zero nem 100%.

**Cons:** Quebra sem aviso se a Meta alterar o formato; o uso pode não estar previsto nos termos.

### Option 3 — Raspar o dashboard de uso com a sessão do navegador

**Pros:** Não depende do endpoint de API.

**Cons:** Mais frágil que o endpoint, exige guardar ou reutilizar sessão de navegador e amplia a
superfície de credenciais. Descartada.

## Decision

Proposta: adotar a Option 2 — ler o endpoint de cotas da assinatura com os limites descritos, e
manter a Option 1 como comportamento de cada chave pay-as-you-go. A decisão só vale depois de
revisão dos termos de uso da Meta pelo responsável do projeto.

## Consequences

- Positivas: o cartão mostra janelas reais de 5 horas e semanal, com preferência de uso ou restante.
- Negativas: uma mudança do endpoint faz a janela ficar indisponível até uma correção; o app se
  identifica com o cabeçalho `muse-code/1.0.2` (`src-tauri/src/meta_accounts/api.rs`), que imita o
  cliente oficial e precisa ser avaliado na revisão de termos.
- Obrigatório: avisar na tela de contas e no login que a leitura não é oficial. O responsável pediu
  para manter a leitura com esse aviso; a revisão dos termos de uso continua pendente.
- Proibido: gravar o token OAuth em disco ou enviá-lo pelo IPC; chamar hosts fora de `api.meta.ai` e
  `auth.meta.com`; tratar janela ausente como zero.
- Obrigatório: intervalo mínimo de 5 minutos por conta para o endpoint de cotas
  (`MIN_KEY_CALL_INTERVAL`), e manter a última leitura válida quando uma atualização falha.

## Confirmation

```bash
grep -n 'MIN_KEY_CALL_INTERVAL' src-tauri/src/meta_accounts.rs src-tauri/src/meta_accounts/refresh.rs
grep -rn 'api.meta.ai' src-tauri/src --include=*.rs | grep -v 'API_ORIGIN\|tests' && exit 1
cargo test -p agents-manager meta_accounts
```

## Notes

- Riscos: o endpoint pode mudar, sair do ar ou ser bloqueado sem aviso; o uso pode violar os termos
  de uso da Meta. Os termos não foram verificados neste registro.
- Gatilho para revisar esta ADR: mudança do endpoint, bloqueio da conta ou publicação de contrato
  público pela Meta. A reavaliação cabe a uma nova ADR que substitua esta.
- Estado atual do comportamento: SPEC-0018 (contas Meta em Coding plans).
