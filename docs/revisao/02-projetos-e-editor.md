# Grupo 2 — Projetos e editor de configurações

**Base:** `b4faae9` (v0.10.1). **Status: parcial** — 2C e 2D concluídas; 2A e 2B pendentes.

## 2C — Diff, confirmação e mascaramento de segredos (UI)

Validação: 22 testes focados verdes; nenhum `console.*`/`toast` com conteúdo nos arquivos do escopo.
Sem BLOCKER; 2 HIGH.

### HIGH — Confirmação de overwrite não invalidada quando o draft muda após a revisão (local)

- `src/features/configs/ConfigEditor.tsx:66-83,157-158,185-187`; `ConfigPanels.tsx:89-93`. Após
  entrar em `reviewing`, editar o draft não limpa `reviewing` nem compara com o snapshot revisado:
  grava sobre a versão externa conteúdo nunca exibido no diff. O fluxo remoto faz certo
  (`RemoteConfigEditor.tsx:202-207` + teste dedicado) — o local não tem equivalente. Mitigantes:
  watcher limpa em mudança externa posterior; `expectedSha256` barra corrida pós-revisão. O bypass é
  sobre a intenção da confirmação — quebra SPEC-0001 fluxo 7/caso 5.
- Menor correção: snapshot `{draft, baseSha256}` ao entrar em `reviewing` e limpar no `onChange` (ou
  exigir igualdade em `canSave`).

### HIGH — Segredo novo no editor raw não é re-detectado; aparece no editor e no Diff com "Hide secrets" ativo

- `src/lib/utils/editor-secrets.ts:61-62` (só desloca spans antigos); `CodeEditor.tsx:96-100`;
  `ConfigEditor.tsx:77,114,143`. Campo novo/inserido não gera span: valor visível no editor e
  literal no Diff mesmo com `reveal=false`. O remoto re-detecta no backend
  (`RemoteReview.tsx:86-89`); o local não tem etapa equivalente. Vazamento para
  screenshots/shoulder-surfing (SPEC-0001 caso 4).
- Menor correção: re-detectar spans sobre o draft a cada mudança (portar detector p/ TS ou preview
  local análogo ao remoto).

### MEDIUM — Cobertura do detector herdada pela UI é estreita

- `crates/core/src/config.rs:35-36,64-79`: regex exige valor entre aspas e chave de lista fechada.
  Segredo em prosa `.md`, TOML sem aspas ou chave fora da lista (`cookie`, `session`, `dsn`) não
  gera span. Menor correção: ampliar detector ou documentar o escopo na UI.

### MEDIUM — Save local grava com um clique, sem revisão

- `ConfigEditor.tsx:157-158,185-187`. SPEC-0001 Goal fala em revisar diff, mas Flow/testes
  consolidam save direto — divergência Goal×Flow a resolver na Spec. Menor correção: decisão de
  produto (passagem pelo Diff ou modal-resumo mascarado, espelhando o remoto).

### LOW — DiffDemoPage renderiza draft cru, sem máscara

- `src/features/diff/DiffDemoPage.tsx:76-85,148-161`; rota em produção (`router.tsx:359`). Dados
  sintéticos, mas editor editável expõe o digitado. Menor correção: read-only, máscara, ou remover
  do build.

Lacunas: sem testes de `editor-secrets.ts`/`redactSecrets`; `ConfigEditor.test.tsx` mocka CodeEditor
com `masked = value` (caminho real não exercitado); sem teste "editar após review" nem "segredo
novo" (F1/F2 sem regressão coberta). Conformidades: máscara é só decoração (buffer intacto no save);
`PromoteButton` tem backstop no backend; watcher invalida revisão em mudança externa.

## 2D — Escrita local segura (core)

Validação: `cargo test -p agents-manager-core --test config --test projects_structured` (13
verdes) + probes em crate temporário fora do repo. **3 HIGH.**

### HIGH — TOML inline: erro ou perda silenciosa de campos/comentários

- `crates/core/src/structured.rs:135-145,186,201-208`. Probe: `sample = { command = 'old' }` ⇒ erro
  "server must be a table"; patch em tabela inline aninhada ⇒ resultado só com o campo patcheado
  (`unknown` e comentário apagados); `env` inline vira seção e perde comentário. Viola ADR-0004.
- Menor correção: `as_table_like_mut()` para `Item::Value(InlineTable)` nos três pontos.

### HIGH — Rename atômico sobre symlink rompe o link

- `crates/core/src/config.rs:132-140,172-181`; IPC não canonicaliza (`configs.rs:30-34`). Probe:
  salvar por `link.json -> real.json` ⇒ link vira arquivo regular, `real.json` intacto — configs via
  dotfiles divergem silenciosamente. Hardlinks/xattrs/ownership também se perdem.
- Menor correção: `fs::canonicalize(path)` antes do persist, ou rejeitar symlink com erro explícito.

### HIGH — JSON estruturado não é cirúrgico: reformata o arquivo inteiro

- `structured.rs:60,99`; `serde_json` sem `preserve_order` (`crates/core/Cargo.toml:13`). Probe:
  indentação da entrada (tab/4 espaços) e ordem das chaves perdidas (reescreve com 2 espaços, ordem
  alfabética); JSONC nem parseia. Contraria ADR-0004; o save de texto livre grava verbatim —
  problema só do caminho estruturado (SPEC-0002).
- Menor correção: curta — registrar como limitação no DoD/UI; correta — edição por
  spans/`preserve_order` + indentação detectada.

### MEDIUM — Números TOML perdem precisão via JSON

- `structured.rs:105-112` (`as_i64` falha p/ u64 > i64::MAX → `as_f64`). Probe:
  `18446744073709551615` ⇒ `18446744073709552000.0`. Correção: `as_u64()` antes de `as_f64()`.

### MEDIUM — TOCTOU residual entre rechecagem de hash e `persist`

- `config.rs:177-181`. Edição externa na janela é sobrescrita silenciosamente; backup guarda
  conteúdo anterior à edição externa (versão intermediária perdida). Correção: documentar risco
  residual; mitigar com auditoria pós-persist/`RENAME_EXCHANGE`.

### MEDIUM — Arquivo inexistente não pode ser criado pelo save

- `config.rs:150` (`fs::read` ⇒ `NotFound`). Probe confirma. Conflita com SPEC-0001 edge case 2
  (entradas `exists=false` editáveis, a confirmar com 2B). Correção: tratar `NotFound` como base
  vazia quando `expected_sha256` indicar ausência.

### MEDIUM — Falha de rotação pós-persist reporta erro de save concluído; backups órfãos

- `config.rs:181-196`. Rotação que falha ⇒ UI recebe `Err` (hash antigo vira `ExternalConflict` na
  retentativa); persist falho acumula backups sem teto. Correção: rotação best-effort após sucesso
  (logar, retornar `Ok`); rotacionar também no erro.

### MEDIUM-LOW — `replace_file_atomic` público, sem backup e sem chamadores

- `config.rs:114-142` — grep: só a definição. API latente que contorna ADR-0004/0005. Correção:
  remover ou `pub(crate)` com requisito documentado.

### LOW — Sem `fsync` do diretório após rename

- `config.rs:171,140,181`. Queda de energia pode perder o rename sem erro. Correção: `sync_all()` no
  diretório pai (Unix).

### LOW — `preview_structured` ignora `expected_sha256`; watcher único

- `structured.rs:229-235` (prévia diverge do save quando disco mudou); `configs.rs:84-86`
  (`WatchState` guarda um watcher: abrir 2º arquivo desregistra o 1º).

## 2A — Projetos e escopo

Validação: testes Rust de registry/discovery e Vitest de ProjectsPage/projects verdes. Núcleo de
registro sólido (canônico, dedup, remoção limpa, persistência atômica em XDG); problemas na
resolução de escopo pós-listagem.

### MEDIUM — Autorização pós-listagem não vinculada a `projectId`/escopo; raízes sobrepostas colapsam global×projeto

- `commands/projects.rs:31-49` vs. `src/lib/ipc/configs.ts:39-58` (read/save/watch só por `path`);
  `mod.rs:144-154` (`authorized_in` aceita **qualquer** raiz registrada, sem `projectId`);
  `crates/core/src/projects.rs:40-48`. Cenários: registrar a home como projeto é aceito (global e
  projeto viram o mesmo arquivo, exibido como "Project"); remover projeto aninhado não revoga acesso
  se outro registrado o cobre; `.codex/config.toml` duplicado perde a categoria clicada no backend.
- Menor correção: rejeitar home (e avisar sobre sobreposição) no registro; propagar
  escopo/`projectId` às chamadas e validar contra a raiz pretendida.

### MEDIUM — Projeto indisponível via rota direta vira "vazio", não "Unavailable"

- `commands/projects.rs:40-46` retorna `Ok(vec![])` p/ indisponível/divergente;
  `AgentConfigsPage.tsx:131-134` mostra "No files found" (≠ caso 10, projeto vazio legítimo).
  `summary()` usa `is_dir()` (segue symlink): raiz trocada por symlink aparece `available:true` na
  lista e só falha ao clicar. `projectId` desconhecido retorna `NotFound` — inconsistente. Correção:
  erro tipado/`available=false` + estado Unavailable com ação de remoção.

### MEDIUM — Entrada de caminho sem normalização

- `projects.rs:41` (canônico direto); `ProjectsPage.tsx:94-101` (só `required`). `~/x` ou caminho
  com espaços ⇒ `InvalidPath` opaco; relativo resolve contra o CWD do processo. Correção: trim +
  rejeitar/expandir não-absolutos e `~/` antes do canônico.

### MEDIUM-LOW — Lock de registro só intra-processo

- `commands/projects.rs:9,16,25` (`Mutex` estático); `projects.rs:55-75` read-modify-write. Duas
  instâncias ⇒ last-writer-wins perde registro. Correção: file lock no core ou instância única
  (grupo 6).

### LOW — Submit/remoção sem guarda de pendência; feedback de duplicado truncado

- `ProjectsPage.tsx:47-71` (duplo clique ⇒ erro espúrio pós-sucesso); `ipc-errors.ts:87-93` descarta
  o `id` de `DuplicateProject` (SPEC-0002 caso 2 pede link p/ o existente).

### LOW — Registry inválido trava todas as operações, inclusive remover

- `projects.rs:8-14` parse tudo-ou-nada: entrada malformada quebra list/register/remove e ids
  duplicados tornam a resolução ambígua. Correção: parse tolerante por entrada + quarentena.

## 2B — Editor e validação

Validação: Vitest focados (6) e `cargo test projects_structured` (7) verdes; snippet `bun -e` sobre
`parseStructured`/`validateConfig`. **1 HIGH.**

### HIGH — Formulários estruturados não removem nem renomear itens

- `McpForm.tsx` (sem remoção), `McpEnvRows.tsx:19-65`, `SettingsForm.tsx` (sem remover chave),
  `structured.rs:76-97,179-209` (backend só upsert), `StructuredEditor.tsx:48-54`. Revogar
  `env`/servidor MCP exige cair p/ Raw; esvaziar valor salva `""` em vez de apagar; renomear
  impossível (`readOnly` nomes existentes). Correção: botões de remoção + backend tratar lista
  completa como verdade (ou sentinela de deleção).

### MEDIUM-ALTA — `parseStructured` descarta silenciosamente tipos fora do modelo; edição apaga dados no disco

- `structured.ts:41-48` (filtra `args`/`env` não-string, `enabled` default `true`); Rust substitui
  `env` inteiro (`structured.rs:96,201-208`). Verificado: `{"PORT":3000}` some do modelo e a edição
  posterior apaga o valor do arquivo. Correção: bloquear modo Structured com alerta quando houver
  tipos fora do modelo, ou preservar valores crus intactos.

### MEDIUM — Validação semântica de MCPs quase inexistente

- `StructuredEditor.tsx:43-47`, `McpForm.tsx:143` (args vazios geram `[""]`), `McpEnvRows.tsx`
  (chave vazia/duplicada), `structured.rs:32-55` (aceita `command:""`/`url:""`, colapsa env
  duplicado). Servidor novo pode ser salvo sem comando. Correção: validar no preview TS **e**
  espelhar no Rust.

### MEDIUM — `validateConfig` só checa sintaxe e apaga o diagnóstico

- `config-validation.ts:3-13` (catch descarta erro); raiz `[]` passa na UI e falha no backend
  (`structured.rs:61-63`). Sem linha/coluna. Correção: propagar `error.message` + validar raiz
  objeto no front.

### MEDIUM — Inconsistência TOML×JSON: `null` e números grandes

- `StructuredEditor.tsx:56-62`, `SettingsForm.tsx:34-46`, `structured.rs:132,105-112`. `null` em
  TOML só falha no Rust, sem explicação; números grandes perdem precisão (ver 2D). Correção: validar
  por formato no front + campo multilinha p/ valores compostos.

### MEDIUM-BAIXA — JSON estruturado é re-serializado por inteiro

- `structured.rs:99` — mesma causa raiz do HIGH de 2D (não cirúrgico); diff ruidoso. Ver 2D.

### LOW — UI guidelines: 2 CTAs primários, strings hardcoded, sem toast de sucesso

- `ConfigEditor.tsx:185-187` + `StructuredEditor.tsx:99-101` (dois `default`); strings EN fora do
  catálogo; nenhum `toast.success`. Correção: Preview `outline`, chaves i18n, toast após save.

Lacunas: sem testes de remoção/rename, tipos não-string, raiz não-objeto, `null` TOML, preview
ignorando `expected_sha256` (`structured.rs:213-241`); Storybook/E2E/visual não executados.
Conformes: comentários TOML e chaves desconhecidas preservados; troca stdio↔http limpa campos;
bloqueio de Structured com sintaxe inválida; máscara de `env` com dica `${VAR}`.

## Integração do grupo

Cenário "abrir config de projeto → alterar externamente → salvar" **não foi executado em runtime**
nesta rodada. Por leitura de código + testes, a cadeia se sustenta no hash do backend
(`expectedSha256` barra escrita em conflito, backup rotacionado), mas tem três elos fracos
confirmados: (1) a confirmação de overwrite local não é invalidada ao editar o draft após rever o
diff (2C-F1, HIGH) — o hash protege contra corrida, não contra confirmar conteúdo nunca exibido; (2)
a prévia estruturada ignora o hash esperado (2B/2D), podendo mostrar diff obsoleto; (3) a
autorização pós-listagem não amarra escopo/`projectId` (2A-F1), então raízes sobrepostas colapsam
global×projeto e a revogação por remoção não é confiável. Completam o quadro: escrita TOML inline
destrutiva e rename-sobre-symlink (2D, HIGH) e segredo novo não re-detectado no editor raw (2C-F2,
HIGH) — os dois modos de uso ("estruturado" e "raw") falham justamente nos cenários que prometem
proteger.
