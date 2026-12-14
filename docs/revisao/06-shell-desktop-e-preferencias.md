# Grupo 6 — Shell desktop e preferências

**Base:** `b4faae9` (v0.10.1). **Status: completo** — 6A, 6B, 6C e 6D concluídas. Nenhuma sessão
gráfica real foi exercitada; achados de runtime são por leitura de código + testes unitários.

## 6A — Navegação, atalhos e acessibilidade

Validação: `shortcut.test.ts` + `AppPreferencesMenu.test.tsx` (14 verdes); e2e visual não executado
nesta trilha.

### MEDIUM — Preferências inacessíveis abaixo de `md` (375–767px)

- `sidebar.tsx:226` (footer `hidden … md:flex`), `router.tsx:284-286` (único `AppPreferencesMenu`),
  `sidebar.tsx:261`. Settings (tema/idioma/ambientes/atalhos) some em viewport estreito; resta
  `Mod+,` inútil em toque. E2E `visual-a11y.spec.ts:139-142` pressupõe clicar Settings a 480px —
  expectativa contraditória com o CSS. Correção: remover `hidden` do footer em `<md` ou montar o
  menu também no header web.

### MEDIUM — Links da sidebar colapsada sem nome acessível; sem `aria-current` nas subrotas

- `router.tsx:238-249` (sem `aria-label`, rótulos `display:none` quando colapsada — tooltip não é
  nome acessível); `router.tsx:240` (`exact: true` ⇒ TanStack só emite `aria-current` em match
  exato, confirmado na lib instalada, embora o destaque visual use o 1º segmento). Correção:
  `aria-label={label}`; remover `exact` ou `aria-current` manual.

### MEDIUM — Troca de rota não move foco nem zera rolagem interna

- `router.tsx:314,326-333,447-454` sem `scrollRestoration`, sem efeito por `pathname`, sem
  `document.title`. Rolagem/foco persistem entre páginas; foco pode cair no `body` ao fechar a
  paleta navegando. Correção: efeito em `pathname` zerando `scrollTop` e focando `main` (exceto
  montagem inicial).

### MEDIUM — Atalho global da bandeja dispara dentro de campos editáveis/diálogos; sem validação cruzada

- `router.tsx:126-136` (guarda só `[data-shortcut-recorder]`). `Ctrl+Shift+T` dentro do editor
  alterna a bandeja em vez da ação do editor. `HotkeySettings.tsx:19-29` e
  `TrayShortcutDialog.tsx:60-67` não validam conflitos entre si (`Mod+K` nos dois dispara ambos);
  sequências e F-keys puras aceitas como bandeja têm comportamento padrão suprimido. Correção:
  ignorar alvos editáveis/diálogos; checagem cruzada; rejeitar `F5`/`F12`/combos com `Tab`.

### MEDIUM-BAIXA — Gravador da bandeja quebra `Shift+Tab` e ativação por teclado

- `TrayShortcutDialog.tsx:50-71` só libera `Tab`/`Escape` sem modificadores; foco preso (só tab para
  frente), `Space`/`Enter` no botão viram erro. Correção: liberar `Tab` com qualquer modificador;
  capturar só com botão focado.

### LOW — Paleta incompleta no desktop; strings do shell fora do i18n; `/demo` alcançável por hash manual; `DesktopTitleBar` sem landmark

- `command-palette.tsx:23,88-120` (sem Projetos/Biblioteca/Contas no desktop); literais EN em
  `router.tsx:87-91,147-152`, `DesktopTitleBar.tsx:79`, `shortcut.ts:149,154,159`;
  `router.tsx:356-360` (`/demo` sem guarda no desktop, ao contrário de `/accounts*`);
  `DesktopTitleBar.tsx:103-106,152-154` (raiz `div`, `fieldset` sem `legend`). Correções: derivar
  itens dos links, mover strings p/ catálogos, guarda simétrica, `<header>`/`legend sr-only`.

Lacunas: sem browser/Tauri/axe-leitor-de-tela; sem testes p/ `CommandPalette`, `Sidebar`, rotas,
`TrayShortcutDialog`; nota de fronteira p/ 6C — `App.tsx:62-64` decide janela de bandeja por
`startsWith("#/tray-menu")` só no render.

## 6B — Preferências, tema e idioma

Validação: `cargo test preferences` (6 verdes); Vitest (13 verdes); `check:i18n` exit 0 (com
falso-negativo confirmado, F6).

### HIGH — Desligar atualização automática de cotas não persiste no Rust (volta no restart)

- `domain.rs:511-517`, `preferences.rs:344-373`, `lib.rs:201-204`, `tray.rs:1505-1521`.
  `skip_serializing_if=None` omite a chave; ausente deserializa como `Some(3)` — impossível
  distinguir "desligado" de legado. O teste codifica a perda (salva `None`, relê `Some(3)`). UI
  mostra "desligado" (espelho `localStorage`), bandeja volta a polling de 3 min. (Mesmo achado em
  7A.) Correção: serializar `null` explícito + deserialização double-`Option`; trocar o teste por
  round-trip fiel.

### MEDIUM-ALTA — Duas fontes de verdade p/ intervalo de cotas, com corridas e falha silenciosa

- `quota-refresh.ts:46-67`, `AppPreferencesMenu.tsx:77-80,185-190`, `DesktopSetting.tsx:82-92`.
  Cliques rápidos = escritas get+set fora de ordem; mutação desktop usa snapshot que o setter de
  cotas nunca atualiza no cache; IPC fire-and-forget com `catch` que engole (try/catch dos
  chamadores só pega throw síncrono). Após restart, bandeja usa intervalo diferente do exibido.
  Correção: serializar escritas + atualizar cache no sucesso; toast+rollback em falha.

### MEDIUM — `set_app_preferences` aplica efeitos fora de ordem: sucesso/erro mentem p/ a UI

- `commands/preferences.rs:107-118`. Cenário 1: atalho do SO muda antes de `save_preferences` falhar
  (sem rollback). Cenário 2: `sync_autostart` falha após persistir ⇒ UI mostra erro como se nada
  salvasse (inverso do edge case 5 da SPEC-0014). Correção: persistir → estado → efeitos; em falha
  de efeito, rollback completo antes de retornar erro.

### MEDIUM — Preferências corrompidas ligam autostart silenciosamente no boot

- `commands/preferences.rs:14-26,78-85`, `preferences.rs:215-230`. `unwrap_or_default()` p/ qualquer
  erro ⇒ defaults com `launch_on_startup=true`; setup sincroniza autostart antes de a UI mostrar
  "could not load". Efeito colateral de SO a partir de preferência declarada ilegível. Correção:
  distinguir `NotFound` de erro de parse/IO (pular syncs + logar); `load_initial_preferences`
  retornar `Result`/`Option`.

### MEDIUM — Tema não propaga entre janelas; strings fixas em inglês com falso-negativo do guard

- `ThemeProvider.tsx:27-72` não assina `storage` (o idioma assina, `i18n.ts:115-124`); janela da
  bandeja é criada uma vez e nunca recarrega ⇒ temas divergentes até restart. Literais em
  `AppearanceSetting.tsx:40-42`, `use-tray-preferences.ts:33-61`, `HotkeySettings.tsx` escapam do
  guard (`check-i18n-conventions.ts:240-255,366-381` só acusa literal puro;
  ternários/templates/argumentos condicionais retornam `[]` — confirmado por chamada direta).
  Correções: assinar `storage` no tema; mover textos p/ chaves + estender guard com fixture de
  regressão.

### LOW — Flash de tema claro a cada abertura (tema escuro)

- `index.html:1-13` sem script inline; classe só em `useEffect` pós-mount (idioma inicializa
  síncrono e não sofre). Correção: script inline mínimo lendo `agents-manager-theme`.

Lacunas: restart desktop real não executado (reaplicação no boot só por leitura); sem testes p/
`i18n.ts`, evento `storage` do tema, ordem de efeitos de `set_app_preferences`, erro de
`load_initial_preferences`; sem `fsync` de diretório em `save_preferences` (baixa durabilidade, não
elevado).

## 6C — Bandeja, popover e janela

Validação: `cargo test -p agents-manager tray` (38 verdes); `node --check`/`bash -n`/`docs-check`
ok. Sem sessão gráfica — achados de runtime por leitura.

### MEDIUM — Autostart com `Exec` velho nunca é reescrito após mover/atualizar o binário

- `commands/preferences.rs:17-25` só chama `enable()` se `!currently_enabled`; `is_enabled()` do
  plugin só checa existência do arquivo `.desktop`, não o caminho. Mover o AppImage ⇒ login
  silenciosamente quebrado com UI ligada. Correção: `enable()` sempre que preferência é `true`
  (idempotente, regrava com exe atual).

### MEDIUM — Falha de autostart aborta a inicialização do app

- `lib.rs:226-229` (`sync_autostart_with_preferences(...)?` no setup) — `~/.config/autostart` sem
  escrita/disco cheio ⇒ app não abre por função acessória. Correlato em `set_app_preferences`
  (preferência salva, UI recebe erro). Correção: logar e seguir no startup; não mascarar sucesso
  parcial persistido no comando.

### MEDIUM — `Shutdown`/`Update` da bandeja SNI podem ser descartados silenciosamente

- `sni_tray.rs:313` (canal 16), `:443-449` (`try_send` ignorado), `:385-417` (receptor dorme 80ms).
  Rajada de `Update` (animação a cada 83ms) + dismissões ⇒ `Shutdown` descartado ⇒ tarefa D-Bus
  nunca morre ⇒ ícone fantasma clicável. Correção: envio garantido p/ `Shutdown`
  (bloqueante/unbounded) + logar descartes.

### MEDIUM — Posição pinada reutilizada sem clamp à work-area

- `tray.rs:344-352` (clique clampado) vs `:450-458` (pin só valida canto sup. esquerdo dentro de
  monitor). Pin perto da borda/resolução trocada ⇒ popover cortado com controles inacessíveis.
  Correção: passar pin pelo mesmo clamp.

### MEDIUM-BAIXA — `PROGRAMMATIC_MOVE` expira em 25ms; `Moved` tardio sobrescreve âncora

- `tray.rs:462,478-491,1594-1599`; código admite limitação do Wayland puro (`lib.rs:296-298`).
  Compositor centraliza após 25ms ⇒ pin destruído. Correção: suprimir `Moved` por tempo/geração
  desde o move programático (~500ms).

### MEDIUM (a confirmar em sessão gráfica) — Fechar janela principal com `minimizeToTray=false` não encerra o processo

- `tray.rs:1583-1590` só intercepta com preferência `true`; `tray-menu` criada no setup com
  `CloseRequested` sempre `prevent_close` (`1608-1611`); nenhum `ExitRequested` fora do restart de
  AppImage. Processo fica vivo só com ícone na bandeja. Correção: destruir `tray-menu` e sair nesse
  caso; confirmar em sessão gráfica.

### LOW — Escala de monitor misto; autostart ligado por padrão (inclusive legado)

- `tray.rs:424-428` (escala da janela do popover p/ qualquer monitor; mitigado pelo XWayland
  forçado); `domain.rs:486-510` (`default_launch_on_startup = true` também p/ JSON legado sem
  campo). Correções: converter por monitor ou documentar; default `false` se não intencional
  (decisão a registrar).

Lacunas: popover/extensão GNOME em Shell real não verificados; `sni_tray.rs` tem 1 teste; ADR-0014
segue `proposed` apesar de implementado e citado em `lib.rs:297`.

## 6D — Atualizador

Validação: Vitest updater/UpdatesSetting (5 verdes); fonte do plugin 2.14.1 lida (JS+Rust);
`latest.json` público da v0.10.1 inspecionado (metadados). Nenhum download real executado.

### MEDIUM — Progresso não compartilhado entre banner e Settings; 2º chamador perde o callback

- `updater.ts:43-66` (`installInFlight` captura só o 1º `onProgress`),
  `use-app-updater.ts:29-30,54-66`, `UpdatesSetting.tsx:25`, `router.tsx:118,300-313`. Instâncias
  separadas com `useState` próprio; "compartilhado" vale só p/ `isInstalling`. Correção: progresso
  em estado compartilhado único ou múltiplos ouvintes.

### MEDIUM — Sem timeout em check/download: travamento permanente sem cancelamento

- `updater.ts:49,76`, `lib.rs:340` — plugin 2.14.1 tem default `timeout: None` (nenhum timeout total
  do reqwest). Botões desabilitados para sempre. Correção: `timeout` explícito no check e
  equivalente no download.

### MEDIUM — `Update.close()` nunca chamado (vazamento por check)

- `updater.ts:49-67` — wrapper não expõe `close`; cada check com versão cria recurso Rust retido por
  `staleTime: Infinity`. Correção: expor `close()` e fechar o anterior ao rechecked/dispensar.

### MEDIUM — CI não prova que a chave privada corresponde à `pubkey` embutida

- `release.yml:47-61,144-159`, `tauri.conf.json:48`. Secret rotacionado sem atualizar pubkey ⇒
  release publica e clientes instalados rejeitam para sempre (correção viria pelo update rejeitado).
  Correção: derivar pubkey da privada no release e falhar se divergir. (Mesmo achado de 7D-6, lá
  classificado MÉDIA.)

### BAIXA-MÉDIA — `.deb`/`.rpm` recebem oferta in-app contrariando o README; `aria-live` por chunk

- `latest.json` real traz `linux-x86_64-deb/-rpm` assinados; plugin instala via `dpkg -i`+`pkexec`
  sem aviso prévio (cancelar perde ~100MB baixados) — README diz "manual updates".
  `AppUpdateBanner.tsx:29-41` anuncia a cada chunk `Progress` (leitores de tela inundados, re-render
  por chunk). Correções: alinhar README/suprimir oferta deb/rpm + avisar elevação; propagar só
  mudança de percentual inteiro/throttle.

### LOW — Web afirma falsamente estar atualizado; `tauri dev` pode "atualizar" o binário de debug; erros mal atribuídos; dispensa só na sessão

- `UpdatesSetting.tsx:25` força `useAppUpdater(true)` sem gate desktop (web mostra "versão mais
  recente"); `lib.rs:337-349` registra updater em dev sem o guarda `is_dev` que o autostart tem;
  `UpdatesSetting.tsx:28,116-121` mistura erro de install sob título de check e nunca limpa
  `installError`; `router.tsx:115-117` dispensa só em memória (reaparece a cada restart) e não há
  opt-out do auto-check. Correções pontuais em cada ponto.

Lacunas: hook sem teste; sem e2e do updater; `downloadAndInstall`+`relaunch`, `pkexec` e rede
lenta/offline não exercitados (deliberadamente).

## Integração do grupo

Cenário "mudar preferência que afete janela/bandeja → reiniciar → conferir reaplicação" **não foi
executado em runtime** (sem sessão gráfica). Por leitura, a reaplicação no boot existe
(`PreferencesState` do arquivo alimenta minimize-to-tray, atalho global e autostart; tema/idioma com
fallback síncrono), mas três defeitos quebram a promessa nos seus próprios termos: a preferência de
cotas desligada não sobrevive ao round-trip arquivo (6B HIGH — idêntico em 7A), preferências
corrompidas ligam autostart no boot (6B) e `Exec` velho de autostart nunca é corrigido após mover o
binário (6C) — os três convergem para "o estado do SO diverge silenciosamente do que a UI mostra".
Na superfície: tema não propaga entre janelas (6B), preferências somem em viewport estreito (6A) e o
atalho da bandeja sequestra teclas em campos editáveis (6A) — a camada de shell é funcional nos
caminhos felizes de desktop largo, mas degrada sem sinal nos estreitos, no teclado e no restart.
