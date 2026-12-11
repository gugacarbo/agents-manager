---
status: accepted
date: 2026-12-10
builds-on: [ADR-0001]
superseded-by: null
deciders: []
---

# Adotar i18next com catálogos empacotados para a interface React

## Context and Problem

O usuário solicitou internacionalizar o app, investigando opções de biblioteca e conduzindo um
brainstorm para decidir. A interface React hoje exibe textos fixos em inglês espalhados por `src/`
(295 arquivos varridos sem nenhuma lib de i18n), e `docs/context/ui-guidelines.md` declara que os
textos da interface ficam em inglês por convenção. O `src-tauri/` não tem nenhuma infraestrutura de
i18n (nenhum crate de gettext/fluent/rust-i18n, nenhum diretório de locale, nenhum campo
`localization` no `src-tauri/tauri.conf.json`), e as mensagens de erro IPC são majoritariamente
`Result<_, String>` em inglês. A janela principal e o menu React da bandeja
(`src/features/claude-accounts/TrayMenuView.tsx`, hash `#/tray-menu` resolvido em `src/App.tsx`) são
superfícies React; tooltips nativos da bandeja e erros do Rust são outra fronteira.

## Decision Drivers

- O app é 100% local (Tauri v2, `AGENTS.md`): traduções devem ser empacotadas no binário, sem
  servidor, backend HTTP ou download em runtime.
- A troca de idioma precisa ser imediata, sem reiniciar o app, nas duas janelas React.
- As chaves devem ser tipadas (erro de compilação em chave ou placeholder inexistente), no padrão de
  tipagem forte do repo (`bun run check` com `tsc --noEmit`).
- O catálogo de referência deve permanecer o inglês atual, para não reescrever copy aprovada nem
  quebrar testes existentes que assertam textos em inglês.
- A solução não pode exigir etapa de compilação de catálogos nova no Vite nem infraestrutura Rust de
  i18n nesta entrega.

## Considered Options

### Option 1 — Dicionário caseiro tipado (menor mudança)

Um módulo `src/lib/i18n/` próprio com catálogos JSON, `t()` tipado e hook React, sem dependência
nova.

**Pros:** zero dependência e zero etapa de build; controle total da API. **Cons:** manutenção
permanente de fallback, detecção de idioma, plurais e formatação locale-aware — reinventar o que
i18next já resolve; ecossistema de ferramentas (extração, tipos gerados) inexistente.

### Option 2 — i18next + react-i18next com recursos empacotados

`i18next` inicializado de forma síncrona com `resources` JSON importados no bundle (sem backend
HTTP), `react-i18next` para `useTranslation`/`Trans`, chaves tipadas a partir do catálogo de
referência em inglês (`CustomTypeOptions`), `fallbackLng: "en"` e `supportedLngs: ["en", "pt-BR"]`.

**Pros:** recursos inline tornam a inicialização síncrona e offline por construção; fallback,
plurais, interpolação e formatação (`Intl`) já resolvidos; tipos gerados a partir das chaves; alinha
com o ecossistema React/Vite sem etapa de compilação. **Cons:** adiciona duas dependências runtime
(`i18next`, `react-i18next`); a disciplina de chaves depende de convenção e de guard no CI para
impedir regressão para strings fixas.

### Option 3 — Lingui

Macros de compilação (`@lingui/react`, plugin Vite, CLI) com extração automática de mensagens e
catálogos `.po`/JSON compilados.

**Pros:** extração automática mantém catálogos sincronizados com o código; mensagens ricas com JSX
sem restrição; tooling maduro de validação. **Cons:** introduz etapa de compilação de catálogos no
build Vite e macros no lugar de chamadas `t()`; custo de aprendizado e de pipeline maior que o
necessário para dois idiomas empacotados.

## Decision

Adotar **i18next + react-i18next** com catálogos JSON empacotados no bundle (Option 2), com o inglês
como idioma de referência e fallback, para a interface React do app.

A inicialização ocorre com `resources` importados de forma síncrona (sem `i18next-http-backend` nem
detector de idioma baseado em rede), `fallbackLng: "en"` e `supportedLngs: ["en", "pt-BR"]`. As
chaves são tipadas a partir do catálogo de referência em inglês. A preferência de idioma do usuário
e a formatação locale-aware (datas, números, moedas) seguem a SPEC-0020; textos nativos do Rust e
erros IPC ficam fora desta decisão.

## Consequences

- **Positivas:** troca de idioma imediata sem rede; fallback garantido para o inglês; chaves e
  placeholders validados pelo `tsc`; catálogos revisáveis em JSON no repo.
- **Negativas:** duas dependências novas no bundle; migração de todas as strings fixas visíveis em
  `src/` para chaves (trabalho mecânico grande, guiado pela SPEC-0020); textos nativos do Rust
  continuam em inglês até decisão própria.
- **Obrigatório:** catálogos `en` e `pt-BR` empacotados no build, sem carregamento por rede em
  runtime; toda string visível controlada pelo frontend (incluindo `aria-label`, toasts e textos
  alternativos) passa por chave de tradução; chave ausente em `pt-BR` cai para o inglês, nunca para
  a chave crua.
- **Proibido:** buscar traduções por HTTP/fetch em runtime; introduzir i18n no Rust (crate de
  gettext/fluent) como parte desta decisão; traduzir conteúdo gerado pelo usuário, nomes próprios,
  caminhos de arquivo ou chaves de configuração.

## Confirmation

```bash
grep -rn "i18next-http-backend\|http-backend" src/ package.json
test $? -eq 1              # exit 0 — nenhuma tradução buscada por rede
bun run check:guards       # exit 0 — guard de i18n acusa string visível fixa sem chave em src/
python3 scripts/docs-check # exit 0 — integridade CASA deste ADR e da SPEC-0020
```

## Notes

- Decisões do owner registradas na SPEC-0020 (2026-12-10): idioma inicial sem preferência salva
  segue o sistema e a preferência é persistida no `localStorage`, compartilhada entre as janelas.
  Nenhuma das duas é decidida por este ADR. O guard de i18n citado na Confirmation é parte do escopo
  da implementação (SPEC-0020) — sem criá-lo e ligá-lo a `bun run check:guards`, a verificação não
  comprova nada.
