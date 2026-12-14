# Grupo 3 — Biblioteca e sincronização

**Base:** `b4faae9` (v0.10.1). **Status: completo** — 3A, 3B, 3C e 3D concluídas.

## 3A — Catálogo e persistência

Validação: testes de catálogo/fonte em `crates/core/tests/library.rs` (16 verdes, incl. isolamento
source/state) e Vitest de `src/features/library/` (16 verdes). **1 HIGH, 1 ALTA/MÉDIA.**

### ALTA — `source_path` do `index.json` confiado sem contenção: ler/escrever/apagar fora da biblioteca

- `crates/core/src/library.rs:237-258` (`metas`), `:598-601` (`save_item_with_state`), `:773-788`
  (`delete_item_with_state`). Sem match na varredura de disco, `idx.source_path` é preservado
  verbatim; save grava (`atomic`) e delete faz `remove_file`/`remove_dir_all` sobre esse caminho sem
  verificar contenção em `source_dir` (nem escape via symlink). Biblioteca movida/clonada (ADR-0005
  incentiva Git/dotfiles) ou `index.json` adulterado ⇒ item "normal" na UI lê/sobrescreve/apaga
  arquivo — Skill: diretório inteiro — fora da biblioteca.
- Menor correção: em `metas`/`get`, descartar/reparar entradas com `source_path` resolvido fora de
  `source_dir`, derivando de `path_for(category, agent, slug)`; teste com índice apontando para
  fora.

### ALTA/MÉDIA — Identidade do item não escopada à fonte; alvo SSH sempre "In sync"

- `library.rs:358-375` (`status`), `:408-412`, `:469-473`, `:1399-1416`. `sync-state.json` é único
  p/ Local e SSH (isolamento intencional, testado), mas `item()` filtra alvos só por `item_id`:
  mesmo `id` nas duas fontes (`mcps--x`) mistura vínculos; `status()` retorna `InSync` incondicional
  p/ links SSH (teste trava o comportamento); `unlink` casa por `item_id`+`target_path` ignorando
  `ssh_env_id` e pode remover o vínculo errado. Contraria SPEC-0003 caso 8. Correção: chave de
  vínculo incluir fonte/`ssh_env_id`; SSH exibir "não verificado" (ou checar remotamente sob
  demanda). (Mesmo defeito de 3D-5.)

### MEDIUM — Item fantasma: arquivo some, item continua normal no catálogo

- `library.rs:242-256`, `:437-461`, `:476-477`. `metas` mantém entrada sem arquivo; `item()`
  converte `NotFound` em conteúdo vazio válido, mas editor/prévia/sync falham inteiros. Correção:
  podar/omitir entradas sem arquivo em `list_items_with_state` (mantendo caminho de exclusão) +
  teste de listagem.

### MEDIUM — `delete_item` não limpa vínculos em `sync-state.json`

- `library.rs:768-798` (`_state_dir` ignorado). Links órfãos "ressuscitam" p/ item futuro com mesmo
  `id`; estado acumula lixo. Correção: reter `item_id != id` e persistir ao deletar.

### MEDIUM — UI engole falha ao ler a fonte e não reseta estado ao trocar Local × SSH

- `LibraryPage.tsx:47-66,104,114-117`; `SyncDestinations.tsx:118-121`.
  `getSource().catch(() => null)` ⇒ `sourceIsSsh=false` libera symlink mesmo com fonte real SSH; na
  troca, estado montado sob a fonte anterior (editor/prévia) continua vivo sob a nova. Correção:
  propagar erro p/ `ErrorState` (desconhecido desabilita ações); limpar `selected/editing/importing`
  na troca ou incluir fonte na `key` dos painéis.

### LOW — Persistência sem trava interprocesso; rename sem checar unicidade

- `library.rs:548-601,1183-1202,1320,1362` read-modify-write integral com lock só em processo
  (`commands/mod.rs:48-54`): duas instâncias ⇒ lost update. `save_item_with_state` no update não
  valida nome duplicado (`:550-566` vs criação `:575-577`). Correção: lockfile ou single-instance;
  validar unicidade no update.

Lacunas: sem teste p/ `source_path` fora da fonte, mistura de fontes por `id`, item fantasma (só
delete testado), limpeza de vínculos, fonte corrompida/troca com editor aberto, escritores
concorrentes, JSON corrompido. Conformes: escritas atômicas com `sync_all`; `save_source_config`
valida paths Local/SSH; gate de segredos literais no save/promote; descoberta de externos sem
duplicar.

## 3B — Importação

Validação: `cargo test -p agents-manager-core import_` (6 verdes); Vitest `LibraryImport.test.tsx`
(7 verdes). **1 HIGH.**

### HIGH — Overwrite de Skill com destino SSH não remove auxiliares antigos (inclusive segredos removidos)

- `commands/library.rs:1421-1447`; `remote_config.py:789-811,547-556`. Importação local apaga o
  staged (`remove_dir_all`, `crates/core/src/library.rs:1871-1876`), mas o envio remoto só faz
  upsert dos auxiliares presentes — `refs/old.md` com token permanece na biblioteca remota e volta
  em syncs futuros. Limpeza local mascara o problema.
- Menor correção: remover a árvore remota da Skill (`remove_dir_tree_at` já existe no helper) antes
  do write, ou op `replace`; teste com transporte fake.

### MEDIUM — Descoberta/importação SSH ignora "somente ambientes conectados"

- `commands/library.rs:1010-1039` (`all_ssh_environments` = conectados + **todos os registrados**),
  `:1084`, `:1344`; falhas engolidas em `:1125-1129`. Viola SPEC-0012 Flow §2/edge case 6: cada host
  offline custa ~10–25s sequenciais sem sinal na UI. Correção: usar `connected_ssh_environments` (já
  existe) ou emendar a SPEC.

### MEDIUM — Sem fingerprint: importação relê fonte mutada sob confirmação/preview obsoletos (TOCTOU)

- Contrato sem hash (SPEC-0012:60-64); candidatos `crates/core/src/library.rs:1543-1559`; re-leitura
  em `commands/library.rs:1246,1295-1327`; confirmação derivada do snapshot
  (`library-import-utils.ts:194-196`). Segredo novo surgido entre scan e import entra sem
  reconfirmação quando o candidato já tinha segredo confirmado. Correção: `sha256` no
  candidato/seleção verificado no resolve.

### MEDIUM — Overwrite local de Skill é destrutivo e não atômico

- `crates/core/src/library.rs:1863-1894`. Falha na cópia de auxiliares no meio perde a versão
  anterior boa, com `index.json` ainda apontando para ela. Correção: montar em diretório temporário
  no mesmo FS e trocar por rename.

### LOW — Agente de Settings não conferido contra a fonte; `projectId` ignorado

- `commands/library.rs:1230-1245,1382-1387`; `crates/core/src/library.rs:1799-1805` (contraste:
  `promote_to_library` confere, `:373-378`). Seleção adulterada grava item com agente errado.
  Correção: rejeitar divergência no resolve.

### LOW — Descoberta omite candidatos silenciosamente

- Parse inválido/slug inválido/projeto não-canônico/host fora do ar/tetos do helper ⇒ item some sem
  aviso (`crates/core/src/library.rs:1524,1576,1584,1594,1630,1665`;
  `commands/library.rs:1106-1110,1125-1129`; `remote_config.py:223,292-298`). Correção: acumular
  avisos por fonte e exibir no painel.

Lacunas: nenhum teste de `import_to_library` com destino SSH (achado HIGH sem rede de proteção);
fixture `ssh_library_discover.rs` não executada nesta rodada.

## 3C — Prévia e conflitos

Validação: Vitest LibrarySync/SyncPreviewList (5 verdes); `cargo test --test library` (16 verdes);
teste `sync_preview` (1 verde). **1 HIGH.**

### HIGH — Prévia de Skill omite os auxiliares que serão gravados

- Prévia carrega só `SKILL.md` (`crates/core/src/library.rs:476-483,1090-1094`), mas `changed` usa
  fingerprint do diretório inteiro (`:1074-1076,804-820`); apply copia auxiliares (local `:1299`;
  remoto relido **na hora do apply**, `commands/library.rs:938-941`). Muda só auxiliar ⇒ badge
  "Changes pending", diff vazio, auxiliares sobrescritos sem exibição (segredos em auxiliares fora
  do mascaramento). Viola SPEC-0003 ("escrita além do diff revisado"). Correção: inventário de
  auxiliares na prévia + snapshot no apply remoto.

### MEDIUM-ALTA — TOCTOU interno na prévia local

- `crates/core/src/library.rs:1062-1069`: `expectedSha256` relê o arquivo depois do merge computado
  de leitura anterior — edição externa entre os dois faz o apply passar no hash e sobrescrever
  edição nunca exibida. Correção: derivar hash dos mesmos bytes lidos.

### MEDIUM — Alvo SSH "sem mudança" ignora conflito externo no apply

- `commands/library.rs:915-935`: `changed == false` registra vínculo e responde `applied: true` sem
  reler o remoto (local e helper remoto rechecam). Falso positivo de sincronização. Correção: reler
  snapshot remoto também p/ unchanged e comparar hash/fingerprint.

### MEDIUM — Corrida de inspeção pode ressuscitar prévia de outra seleção

- `use-library-sync.ts:78-102` sem token de geração; `LinkedTargets` sem `busy`
  (`LibrarySync.tsx:69-77`). Prévia antiga pareada por índice com seleção nova ⇒ erro opaco.
  Correção: geração incremental + desabilitar `LinkedTargets` em `busy`.

### MEDIUM — Reparar Skill com broken symlink perde a estratégia symlink

- `LinkedTargets.tsx:72-79` monta seleção sem `copy`; backend assume cópia
  (`commands/library.rs:642`); copiar sobre symlink gerenciado falha no apply. `SyncTarget` não
  expõe a estratégia. Correção: expor `strategy` e repassá-la.

### MEDIUM (contratual) — Rules nunca usam symlink, ao contrário da SPEC-0003

- SPEC-0003 promete symlink p/ Skills **e Rules** (linhas 15–18, 76–78); código fixa Rules em cópia
  (`crates/core/src/library.rs:953-965`), testes consagram o desvio. Sem perda de dados, mas spec
  `accepted` com `implemented-by: []` e Verification vazia. Correção: implementar opt-in ou emendar
  SPEC/`PRODUCT.md`. (Mesma divergência em 3D-4.)

### MEDIUM-BAIXA — Seleção duplicada por caminho resolvido aborta a prévia inteira

- `commands/library.rs:627-635` rejeita tudo com `PathNotAllowed`; UI oferece Global + projetos sem
  dedupe por raiz. Correção: dedupe mantendo o primeiro, ou desabilitar raízes repetidas na UI.

### LOW — Warning de symlink existente não bloqueia o Apply

- `crates/core/src/library.rs:1081-1083` emite, `LibrarySync.tsx:102-110` não desabilita. Fail-safe,
  mas prévia deveria se apresentar como bloqueada. Correção: tratar como bloqueante.

## 3D — Aplicação e estado

Validação: `cargo test --test library` (16 verdes); Vitest (5 verdes); `sync_preview` (1 verde). **2
HIGH.**

### HIGH — Falha ao persistir o estado apaga o resultado por alvo e aborta os restantes

- `crates/core/src/library.rs:1342,1362` (`target_hash(...)?`, `write_json(...)?` dentro do braço
  `Ok`); `commands/library.rs:994-1002`; remoto `:918-926,943-952,965-973`. 1º alvo gravado,
  `write_json` falha ⇒ `?` descarta sucessos anteriores, alvos seguintes nunca tentados, frontend só
  mostra toast (`use-library-sync.ts:133-139`). UI diverge do disco. Agravante remoto:
  `RemoteUnconfirmed` (`remote_config.rs:1235-1237`) pode significar escrita ocorrida, classificado
  como `applied:false` (`:982-990`). Viola SPEC-0003 fluxo 5/caso 7. Correção: falha de
  estado/registro virar erro **por alvo** + `continue`, nunca `?` após `write_target`.

### HIGH — Cópia de Skill não atômica, nunca remove auxiliares obsoletos, digest mascara divergência

- `crates/core/src/library.rs:1238-1306`; digest gravado é `target_hash` **pós-escrita** (`:1342`),
  não a fingerprint da biblioteca. Remover auxiliar na fonte + ressync copy ⇒ auxiliar stale
  permanece no alvo e `status()` retorna `InSync` (digest pós-cópia bate com ele), divergência
  eternamente mascarada. Falha no meio deixa skill mista sem rollback (backups de auxiliares
  descartados; só `SKILL.md` retornado). Correção: sync p/ temp irmão + troca por rename; registrar
  fingerprint da biblioteca/exigir igualdade pós-escrita.

### MEDIUM-ALTA — Janela entre gravar alvo e gravar `sync-state.json`; snapshot sobrescrito cego

- `crates/core/src/library.rs:1320` (`links()` uma vez), `:1362`. Crash entre os dois ⇒ alvo sem
  registro; outra instância escrevendo entre load e writes perde links (last-writer-wins). Correção:
  recarregar `links()` antes de cada push (como `record_remote_sync_link` já faz) + file lock.

### MEDIUM — Symlink não é o padrão (nem para Rules) — divergência da SPEC-0003

- Ver 3C ("contratual"). Código, testes e spec contam histórias diferentes.

### MEDIUM — Alvos SSH sempre "In sync"; digest remoto de Skill com semântica diferente

- `library.rs:359-361` (`InSync` incondicional p/ SSH); digest remoto gravado é `hash(SKILL.md)`
  (`commands/library.rs:963-973`) vs fingerprint local — e o helper remoto devolve a fingerprint
  (`remote_config.py:1056-1062`), ignorada. Edição externa no SSH nunca aparece como drift.
  Correção: gravar fingerprint + status remoto real, ou exibir "desconhecido".

### MEDIUM — `status()` mascara erros como "Not linked"

- `library.rs:370-374`: qualquer `Err` de `target_hash` (permissão, symlink na skill) ⇒ `NotLinked`
  com botão Unlink, escondendo a causa. Correção: `Err` não-NotFound ⇒ `Drifted` preservando causa.

### MEDIUM-BAIXA — Preview consumido + frontend não se recupera de falha global

- `sync_preview.rs:40` consome com `.take()`; catch mantém `preview` e não chama `onRefresh`
  (`use-library-sync.ts:104-140`); re-Aply com preview consumido ⇒ `ExternalConflict` opaco.
  Correção: limpar preview + refresh no catch; validar contagem/identidade da saída.

### LOW — Backups incompletos para Skills; `sync-state.json` corrompido paralisa a biblioteca

- Remoto: só `SKILL.md` backupeado, auxiliares sobrescritos sem cópia
  (`commands/library.rs:943-952`; `remote_config.py:1053-1055`), contrariando fluxo 5 da SPEC.
  `read_json` (`library.rs:107-112`) propaga erro de parse sem quarentena. Correções: backup por
  alvo incluindo auxiliares; quarentena + recomeço avisando o usuário.

Conformes (3D): falha por alvo no core p/ conflitos/erros de escrita (loop continua, `:1371-1377`);
guarda `expectedSha256`/fingerprint (`:1271-1274`, inclui teste de auxiliar externo); symlink
explícito sem fallback automático; preview obrigatório e consumível uma vez.

Lacunas (3B/3C/3D): sem teste multi-alvo com falha parcial nem injeção de falha em
`write_json`/`record_remote_sync_link`; sem teste de auxiliar obsoleto; frontend não exercita
apply/unlink/delete (mocks só de preview); SSH ponta a ponta não executado.

## Integração do grupo

Cenário "importar → prévia → aplicar com um alvo falhando" **não foi executado em runtime** (sem
hosts reais nem app desktop nesta rodada). Por leitura de código + testes existentes, a cadeia tem
divergências confirmadas nos três elos: (1) **importação** — overwrite SSH de Skill não limpa
auxiliares removidos (3B HIGH) e a fonte pode mudar entre scan e import sem fingerprint (3B); (2)
**prévia** — auxiliares de Skill são aplicados mas nunca exibidos (3C HIGH), com TOCTOU interno no
hash esperado (3C); (3) **aplicação/estado** — falha ao persistir `sync-state.json` ou ao registrar
link remoto converte sucesso parcial em erro global sem resultado por alvo (3D HIGH), e a cópia de
Skill mascara divergência registrando digest pós-cópia (3D HIGH). A montante, o catálogo confia em
`source_path` sem contenção (3A HIGH) e mistura vínculos entre fontes por `id` (3A/3D). O desenho de
fundo é são (preview obrigatório e consumível uma vez, guarda de hash/fingerprint, falha por alvo no
núcleo p/ conflitos de escrita) — mas a garantia central da SPEC-0003 ("nada é gravado além do diff
revisado") não se sustenta hoje para Skills.
