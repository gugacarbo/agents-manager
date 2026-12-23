---
status: accepted
date: 2026-12-02
builds-on: [ADR-0001, ADR-0005]
superseded-by: null
deciders: []
---

# Posicionar popover da bandeja no GNOME Wayland via extensão

## Context and Problem

No Ubuntu com GNOME Shell 50 em sessão Wayland e `ubuntu-appindicators@ubuntu.com`, o protocolo
`StatusNotifierItem` (`src-tauri/src/sni_tray.rs`) recebe apenas o evento `Event(0, "opened")` do
`com.canonical.dbusmenu` no clique simples, sem informar as coordenadas do ícone no painel superior.
Sem coordenadas de origem, o popover customizado `tray-menu` (`src-tauri/src/tray.rs`) não sabe em
qual posição horizontal o ícone se encontra — especialmente quando extensões como
`top-bar-organizer` reordenam os indicadores na barra — e depende de uma alternância temporária de
status (`Passive` -> `Active` após 80 ms) para dispensar o menu nativo antes de abrir.

## Decision Drivers

- Posicionar o popover `tray-menu` centralizado horizontalmente abaixo do ícone real no painel do
  GNOME Shell 50 em Wayland, respeitando a área útil do monitor e a ordem aplicada pelo usuário.
- Suprimir o menu nativo do `ubuntu-appindicators` diretamente no compositor quando a extensão
  estiver ativa, preservando o comportamento de clique do meio (`SecondaryActivate`) e rolagem.
- Manter funcionamento gracioso quando a extensão não estiver instalada ou habilitada, com fallback
  persistido em disco no diretório de dados da aplicação (`ADR-0005`).
- Evitar acoplamento obrigatório no runtime Rust a APIs privadas do GNOME Shell.

## Considered Options

### Option 1 — Extensão GNOME Shell 50 ESM + fallback persistido em disco

Uma extensão mínima em `extras/gnome-extension/agents-manager-tray@agents-manager/` intercepta
cliques esquerdo e direito no ator `IndicatorStatusIcon` correspondente ao `Id` SNI
`dev.agentsmanager.app`, cancela o evento para não abrir o menu nativo e invoca `ContextMenu(x, y)`
via D-Bus com o centro horizontal do ícone e a base do painel. O backend Rust ancora o popover em
`(x, y)` dentro da área útil do monitor, persiste a última posição conhecida em `tray-position.json`
e mantém o fallback de `dbusmenu` `"opened"` quando a extensão está ausente.

**Pros:** Coordenadas exatas mesmo com `top-bar-organizer` ou múltiplos monitores; elimina o menu
nativo na fonte; fallback imediato via posição persistida sem exigir a extensão.

**Cons:** Exige instalação manual única no diretório local de extensões e novo login no Wayland.

### Option 2 — Apenas fallback por arrasto sem extensão

Manter somente o hack `Passive` -> `Active` no `dbusmenu` `"opened"` e persistir a posição após o
usuário arrastar o popover manualmente.

**Pros:** Zero instalação no GNOME Shell.

**Cons:** A abertura inicial e qualquer mudança de ordem no painel exigem reposicionamento manual e
mantêm o atraso visual de 80 ms do menu nativo.

## Decision

Adotar a extensão opcional do GNOME Shell 50 ESM em
`extras/gnome-extension/agents-manager-tray@agents-manager/` para enviar as coordenadas reais do
ícone via `StatusNotifierItem.ContextMenu(x, y)`, mantendo no `src-tauri` o fallback de `dbusmenu`
`Event(0, "opened")` combinado com a persistência da posição do popover em `tray-position.json` no
diretório de dados XDG (`ADR-0005`).

## Consequences

- **Positivas:** O popover abre alinhado ao ícone na barra superior com clique esquerdo ou direito,
  sem exibir o menu nativo, inclusive quando reordenado pelo `top-bar-organizer`; sem a extensão,
  reabre na última posição salva por `ContextMenu`, `SecondaryActivate` ou arrasto.
- **Negativas:** Mudanças futuras em propriedades internas de `ubuntu-appindicators` (`_indicator`)
  exigem atualização da extensão em `extras/gnome-extension/`.
- **Negativas:** Em sessões Wayland com XWayland, o app roda em X11, porque o Wayland não deixa um
  cliente posicionar a própria janela. Quem define `GDK_BACKEND` ou não tem servidor X mantém o
  backend nativo, e nesse caso o compositor decide onde o popover abre.
- **Obrigatório:** Sem uma bandeja disponível, fechar a janela encerra o app em vez de escondê-lo.
- **Obrigatório:** Manter o fallback `dbusmenu` `"opened"` e a persistência de `tray-position.json`
  funcionais independentemente da presença da extensão; desconectar todos os sinais e fontes GLib em
  `disable()`.
- **Proibido:** Exigir a extensão GNOME Shell como pré-requisito duro para inicialização do
  `agents-manager`.

## Confirmation

```bash
cargo test -p agents-manager tray && python3 scripts/docs-check
```
