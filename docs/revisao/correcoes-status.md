# Status das correções

Pipeline por grupo: fixador MEDIUM+ → revisor → fixador (se restar MEDIUM+) → revisor…, até fechar
todos os MEDIUM+. Depois, 2 rodadas de LOW no mesmo formato (fixador → revisor). Assim que um agente
termina, o próximo do seu grupo é disparado. Sem commits; `Cargo.lock` local pré-existente fica
intocado.

## Rodada MEDIUM+

| Grupo                           | Fixador                                                                                 | Revisor                                                                                                                | Estado                                                                                                                                                                                          |
| ------------------------------- | --------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. Agentes e adapters           | rodada 4: `ses_d8a485143ffeYJ5qrBdlRZUvgD` (rodadas 1–3 anteriores)                     | rodada 4 FECHADO: `ses_d8a46fff1ffekNwmHmeHamOt7E`                                                                     | MEDIUM+ fechados exceto tri-state; rodada 4 aprovada (suíte 19/19). Tri-state + LOWs de leitura mascarada aguardam crate compilar (bindings) — rodada coordenada pós-G5/G3                      |
| 2. Projetos e editor            | rodada 5: `ses_d8a2b0ef5ffet0u9CVw3oxSB9I` (rodadas 1–4 anteriores)                     | rodada 4: `ses_d8a2cd168ffeDrKncuPCPjGwuw` (symlink/legacy FECHADOS; lock parcial estreito)                            | Rodada 5 rodando: restore do lock sem sobrescrever sucessor (hard_link-first/NOREPLACE ou resíduo documentado) + endurecimento opcional de resolved_path                                        |
| 3. Biblioteca e sincronização   | rodada 3: `ses_d8a333d94ffeBgxq4Pm3w3WNBo` (rodadas 1–2 anteriores)                     | rodada 3: `ses_d8a2ac29bffeMh4n2gu9r06jZj` (rodada 2: 6 fechados; dedupe bloqueante)                                   | Fixador rodada 3 concluiu 6 itens (bindings regenerados c/ sentinela verde); revisor rodando                                                                                                    |
| 4. Ambientes SSH                | LOW-1: `ses_d8a3fe002ffe5WGR5Yf2xtZFLf` (rodadas MEDIUM 1–3 anteriores)                 | LOW-1: `ses_d8a33dfe0ffeypaGToASRbHDtt` (3 FECHADO)                                                                    | Fixador LOW-1 concluiu todos os itens (1 parcial: warning UI); revisor rodando                                                                                                                  |
| 5. Coding Plans                 | rodada 2: `ses_d8a2ba9f6ffe1m78wmvHNmRqsN` (rodada 1: `ses_d8a656684ffeJVgVR2XpkvP766`) | rodada 1: `ses_d8a31540dffe43RTS91JoA0BK5` (5A/5C/5D/5E/5F fechados; 5B parcial + bindings)                            | Rodada 2 rodando: rollbackFailed no mapa principal, snapshot sem apagar arquivo do usuário (quarentena/mtime), persist-fail Ok(view), roster Codex via invalidação, clamp/revalidação opcionais |
| 6. Shell desktop e preferências | LOW-1: `ses_d8a29ea6fffeOpC2llHRBlKzP0` (guard + rodadas 1–4 anteriores)                | guard-2 FECHADO: `ses_d8a2bf145ffeakSi3raZjepzul`                                                                      | **MEDIUM+ fechados** (guard i18n aprovado: `??` corrigido, 118 violações reais entram nos LOWs dos donos). Rodada 1 de LOWs do G6 rodando                                                       |
| 7. Fundação e entrega           | rodada 3: `ses_d8a36f699ffe4USQgdaeDmiIV7` (rodadas 1–2 anteriores)                     | rodada 2: `ses_d8a3d4c01ffebih09wvPsZrKiH` (R1/R2/guards/stories fechados; cleanup/pubkey/llvm-cov/bindings pendentes) | Builder FECHADO (chamada única, 79 comandos, sentinela verde; `ipc_smoke` falha só no import do G3). Rodada 3 (cleanup/pubkey/llvm-cov) em paralelo                                             |

## Rodadas LOW (2)

_Pendentes — iniciam por grupo após o fechamento dos MEDIUM+ daquele grupo._

- **G4: ENCERRADO** (MEDIUM+ e LOWs 1–2 aprovados; suíte sshd real sem ambiente).
- **G3: ENCERRADO** (MEDIUM+ e LOWs 1–2 + resíduos i18n aprovados). Freeze: regen bindings (discover
  shape) + fechamento CASA SPEC-0003; nota: `LibraryImportPanel.tsx` 266 linhas (guard de tamanho)
  p/ integração.
- **G6: ENCERRADO** (MEDIUM+ e LOWs 1–2 aprovados; autostart-default mantido como decisão
  registrada; runtime gráfico não exercitado).
- **G2: ENCERRADO** (MEDIUM+ e LOWs 1–2 aprovados; freeze regenera bindings — doc do watcher; leak
  de watchers por sessão registrado como dívida).
- **G7: ENCERRADO** (MEDIUM+ e LOWs 1–2 aprovados; freeze final deve regenerar bindings e re-medir
  llvm-cov com a árvore congelada; knip vermelho por 4 exports de outros grupos — tratar na
  integração).
- **G1**: LOW-2 revisado — tudo fechado exceto wiring do sync no caller (anexado ao fixador G3-LOW1
  em andamento, `commands/library.rs`); nit de doc O_NONBLOCK=0 fica p/ freeze. G1 fecha quando esse
  wiring for revisado.

## Log mais recente

- **Builder Specta FECHADO** (revisor): chamada única `.commands()`, bindings com 79 comandos;
  restos são do G3/G5 (ver abaixo).
- **G3 rodada 4 FECHADA** (revisor): `ipc_smoke` com `sourceSha256` do candidato real, gate intacto;
  `library.ts` limpo (erros anteriores eram de estado intermediário).
- **G2**: MEDIUM+ fechados (revisor rodada 5: lock fecha com hardlink, resíduo sem-hardlink
  documentado aceito; resolved_path não-dir fechado com lacuna LOW de teste). Rodada 1 de LOWs em
  curso (`ses_d8a266835ffesnugRsbuGrREyw`).
- **G4**: LOW-2 em revisão (`ses_d8a29c668ffe9HrKMT3EE1KUfG`).
- **G5: ENCERRADO** (MEDIUM+, LOWs 1–2 e micro-resíduos aprovados). Freeze: regen bindings p/
  `persistFailed`.
- **G6**: LOW-1 em curso; guard i18n FECHADO na revisão (118 violações reais distribuídas às rodadas
  LOW dos donos).
- **G7**: rodada 3 revisada (cleanup/pubkey/satisfies FECHADOS; bindings e llvm-cov PARCIAIS só por
  proveniência temporal — fechar na integração com árvore congelada: regen + re-medição). Rodada 1
  de LOWs em curso (`ses_d8a229940ffedc4mm7nn8Ia6Np`).
- **G1**: MEDIUM+ fechados exceto tri-state (aguarda crate estável p/ bindings + rodada coordenada);
  LOWs do G1 entram após o tri-state.
