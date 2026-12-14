# Grupo 4 — Ambientes SSH

**Base:** `b4faae9` (v0.10.1). **Status: completo** — 4A, 4B e 4C concluídas. Suíte com `sshd` real
isolado não executada em nenhuma trilha (ambiente sem `/usr/sbin/sshd`) — lacuna transversal.

## 4A — Ambientes (cadastro, aliases, seleção)

Validação: testes Rust de aliases/inventory/lib verdes; Vitest `EnvironmentSwitcher` (12 verdes).
Sem HIGH. Positivos: rejeição de alias `-` nas duas camadas;
`BatchMode/StrictHostKeyChecking/ForwardAgent`; teto 64 KiB; ciclo de `Include` contido; descoberta
não executa agentes no host; descarte de inventário obsoleto coberto por teste.

### MEDIUM — Salvar durante a gravação: backend persiste, UI descarta o sucesso

- `ConnectionForm.tsx:77-83,93-115,146-228`; `commands/ssh.rs:46-55`. Digitar/fechar durante o IPC
  incrementa token e zera `busy` (inputs/Cancel nunca desabilitados); ao concluir, `onSaved` é
  descartado mas `save_ssh_environment` já gravou — segundo Save cria cadastro duplicado (id novo
  por chamada, `ssh.rs:91-94`). Correção: desabilitar inputs/Cancel e bloquear fechamento em `busy`,
  ou reconciliar lista mesmo com edição posterior.

### LOW-MEDIUM — Sugestões incluem aliases que o backend recusa

- `ssh_aliases.rs:50-58` × `ssh.rs:21-29` × `environments.ts:56-68`. `Host user@server`, `höst`,
  `srv:2222` são sugeridos mas `valid()` (ASCII `._-`) recusa; TS aceita e falha genérica no
  backend. Correção: mesmo predicado na descoberta/TS, ou ampliar o conjunto seguro.

### LOW — Descoberta tudo-ou-nada, sem teto de bytes por arquivo

- `ssh_aliases.rs:36,47-49,70-78`. Um arquivo incluído binário/erro de glob/shlex descarta **todos**
  os aliases coletados; sem limite de bytes (só 256 arquivos). Correção: erro por arquivo incluído
  não-fatal (preserva parcial + aviso) + teto por arquivo.

### LOW — Inventário/teste não restringe proxy, edição remota sim

- `ssh.rs:205-219` × `:457-480` — destino "OK" no teste falha depois em edição/biblioteca sem
  explicação no ponto. (Causa raiz única com 4B-MEDIUM 1; não é vazamento — `ProxyCommand` é config
  do próprio usuário.) Correção: alinhar flags ou sinalizar proxy na UI (info já vem do `ssh -G`).

### LOW — `Include` condicional/tokens tratados como incondicionais; config de sistema ignorada

- `ssh_aliases.rs:12,44-79`. `Include` em bloco `Match`, tokens `%d`/`~user` não expandidos;
  `/etc/ssh/ssh_config` nunca lido. ADR-0017 define descoberta como informativa, daí BAIXA.
  Correção: rastrear contexto `Match`/expandir tokens, ou documentar.

### LOW — Registro sem validação de conteúdo; duplicados e reordenação silenciosa

- `ssh.rs:55-61,62-72,86-103`; `environments.ts:6-23`. Ids duplicados ⇒ busca pega a 1ª ocorrência
  (`commands/library.rs:85-92`); remover apaga todos; editar move p/ o fim; mesmo destino
  cadastrável N× (cada cópia dispara processos `ssh` na abertura da lista). Correção:
  validar/quarentenar entradas, substituir no lugar, recusar/avisar duplicidade.

### LOW — TOCTOU entre as duas execuções do inventário; `join` sem timeout

- `ssh.rs:504-512,286-312`. Config mudada entre `ssh -G` (porta) e conexão real ⇒ porta exibida pode
  não ser a contatada. Mesmo `join` sem prazo de 4B. Correção: reexecutar `-G` após conectar e
  descartar se divergir; prazo ao `join`.

## 4B — Transporte SSH (`crates/remote/src/ssh.rs`)

Validação:
`cargo test -p agents-manager-remote --test ssh_inventory errors_are_typed_and_timeout_does_not_wait_for_children --exact`
(ok) + experimento local `ssh -G` sem conectar. Teste com `sshd` real não executado
(`/usr/sbin/sshd` ausente) — lacuna, não falha. Sem HIGH.

### MEDIUM — `run()`/inventário não aplica o endurecimento de `remote_command()`

- `ssh.rs:205-219` vs. `:457-480` (este adiciona `ProxyJump=none`, `ProxyCommand=none`,
  `ControlMaster=no`, `ControlPath=none`); `inventory()` (`:504-512`) reimplementa `resolved_port()`
  (`:349-367`) sem a rejeição de proxy. Cenário: alias com
  `ProxyJump`/`ProxyCommand`/`ControlMaster auto` — edição/sessões rejeitam proxy, inventário
  atravessa (pode executar `ProxyCommand` local e reusar master multiplexado sem reautenticação).
  Evidência: experimento `ssh -G` (OpenSSH 10.2p1) confirmou `proxyjump` efetivo com as flags de
  `run()`. Mitigante: config do usuário é fronteira de confiança (ADR-0006) — daí MEDIUM.
- Menor correção: helper único de args endurecidos p/ `run` (modo não-config) e `remote_command`;
  `inventory()` reusar `resolved_port()`. Não aplicar overrides de proxy no modo `-G` (usado para
  detectar proxy).

### MEDIUM — Timeout não é total: threads param após 64 KiB; `join` final sem prazo

- `ssh.rs:276-285` (`take(65537).read_to_end`), `:307-312` (`join` sem deadline). Cenário A: >64 KiB
  em stderr ⇒ thread leitora para de drenar, filho bloqueia até o timeout e vira `Timeout` em vez de
  `Protocol`. Cenário B: filho termina, descendente com `setsid` herdou pipe ⇒ `join()` bloqueia
  além do timeout.
- Menor correção: drenar-e-descartar além do cap (contando overflow); `recv_timeout` nos joins +
  `terminate()`/`Protocol` ao expirar.

### LOW — Binário via `PATH` relativo e ambiente integral herdado

- `ssh.rs:164`, `:189`, `:448`; `host_env()` (`crates/core/src/host_command.rs:22-38`) só remove
  aparas do AppImage. `PATH` gravável/`LD_PRELOAD` herdados pelo filho. Mitigado pelo modelo
  local-first. Correção: `ssh` absoluto e/ou allowlist mínima de ambiente.

### LOW — Classificação de erro por substring (inglês) sobre stderr

- `ssh.rs:313-338`. Mensagem não prevista (config administrativa, `ProxyCommand` localizado) cai em
  `Connection` genérico, embora SPEC-0004 peça distinguir host key/auth/timeout. Conteúdo bruto não
  vaza. Correção: ampliar substratos e/ou fixar `LC_MESSAGES=C`.

### LOW — Timeout por chamada, não por operação; `ConnectTimeout=10` fixo

- `ssh.rs:218`, `:471`; `inventory()` chama `run` 2× (`:505`, `:512`) — até 2× o timeout anunciado.
  Correção: derivar `ConnectTimeout` de `self.timeout` + deadline único.

Conformidades: sem shell local (`Command` + args estruturados, `stdin` nulo, `-T`); anti-injeção de
flags (`valid()` rejeita prefixo `-`, porta `u16>0`, destino de sessão valida `@`);
`BatchMode/StrictHostKeyChecking/ForwardAgent/ClearAllForwardings/PermitLocalCommand` presentes nos
dois caminhos e com precedência sobre a config (confirmado via `ssh -G`); stderr bruto descartado,
mensagens genéricas por classe; spawn `NotFound` ⇒ `ClientUnavailable` tipado; saída ≤64 KiB + UTF-8
validado; `new()` com programa arbitrário só em testes (grep), não alcançável via IPC.

Lacunas: sem teste com saída >64 KiB nem descendente segurando pipe; sem asserção de paridade de
argv `run` × `remote_command`; sem teste das classes de erro por substring fora do `sshd` real. Nota
de fronteira (4C): `remote_config.rs:148` usa `spawn()` direto, sem o retry `ETXTBSY` de
`ssh_sessions.rs:113`.

## 4C — Inspeção e edição remota

Validação: `ssh_config_edit` com fixture SSH falso (2 verdes, incl.
`lost_confirmation_does_not_retry…` com contador de tentativas == 1); testes reais de OpenSSH **não
executados** (`sshd` ausente — panic por ambiente, lacuna registrada). Núcleo sólido e fiel à
ADR-0007: alvos fechados 1:1 Rust×Python, identidade (porta `ssh -G`, fingerprint com `-v`, 5 campos
conferidos no save), `O_NOFOLLOW` por fd, dupla revalidação pré-rename, temp `O_EXCL` 0o600 +
xattrs/ACL + `fsync` arquivo e diretório, backup privado **antes** da escrita (falha aborta),
`RemoteUnconfirmed` sem retry em qualquer camada, token de revisão de uso único consumido antes da
escrita.

### MEDIUM — `verify_remote_config` cunha sessão nova e desmarcada durante save em andamento

- `commands/remote.rs:210-243`; `remote_state.rs:165-180`; `remote.rs:83-99`. Save em voo (rename
  pendente) + `verify` concorrente lê conteúdo pré-rename e publica sessão nova desmarcada com
  documento antigo; dois saves (original + o da sessão nova) podem ambos passar na revalidação e o
  último sobrescreve o primeiro — lost-update reintroduzido na camada de sessão, exatamente a
  corrida que a dupla revalidação do Python minimiza. Hoje mitigado pela inexistência de UI do
  editor remoto (SPEC-0005:18-20); latente.
- Menor correção: estado `SaveInFlight` (marcado em `begin_save`, liberado no retorno do save) p/
  `verify` só publicar sessão desmarcada após save concluído; dedupe de sessões ativas por destino.

### LOW — Tokens de revisão sequenciais previsíveis; `ReviewVault` sem teto nem TTL

- `remote_state.rs:16-19` (contador `remote-N` global p/ handles e reviews), `:32-36` (insere sem
  limite). Chamador IPC já é privilegiado (defesa em profundidade), mas cada review sem save retém
  rascunho completo (potencialmente com segredos) no heap indefinidamente — sessões têm teto de 32,
  reviews não. Correção: token CSPRNG ≥128 bits (prefixos distintos), máx. 1 review pendente/sessão
  e/ou TTL.

### LOW — Deadline único de sessão estourado já no envio do save

- `remote_config.rs:210,270-279`; ordem em `save_config:446-467`. Host lento + snapshot com `fsync`
  consomem os 15s; cliente SSH é morto possivelmente após rename já ocorrido ⇒ `RemoteUnconfirmed`
  espúrio (fail-safe, direção correta). Correção: deadline próprio por requisição no caminho de
  escrita.

### LOW — Temporário órfão com rascunho e modo do alvo se o processo remoto morrer

- `remote_config.py:102-116`: `fchmod` p/ modo do alvo ocorre **antes** da escrita; limpeza só no
  `finally` (não roda em `SIGKILL`/queda do host); sem varredura de `.agents-manager-*`. Queda entre
  temp e rename deixa rascunho novo (pode conter segredo novo) legível conforme o modo do alvo.
  Correção: escrever 0o600, `fchmod`/xattrs após `fsync` e antes do rename; varrer órfãos antigos.

### LOW — `validate_draft` compara `projects` via serde; escrita é textual crua

- `remote_config.rs:5-23` × `remote_config.py:88,111-112`. Chave `"projects"` duplicada passa
  (last-wins dos dois lados hoje — risco hipotético de parser differential). Correção: rejeitar
  duplicatas na validação ou comparar a sub-string bruta.

### LOW (observação) — Snapshot de leitura não atômico

- `remote_config.py:65-83` lê bytes e depois coleta xattrs do fd: escritor in-place que muda só
  xattrs no intervalo faz o documento ligar sha antigo a metadata novo. Sem perda de conteúdo
  (revalidação final relê tudo). Correção: `fstat`+xattrs antes e confirmação idêntica ao final.

## Integração do grupo

Cenário "perda de conexão durante a gravação" está evidenciado **na crate** (fixture: exatamente 1
tentativa, `RemoteUnconfirmed`, backup presente — sem retry), mas **não ponta a ponta** via
`RemoteState`/comandos, e o editor remoto não tem UI (SPEC-0005). Os achados de consistência entre
caminhos são transversais: inventário/teste (4A) não aplica o endurecimento de proxy da edição
(4B/4A — destino "OK" que falha depois), e a sessão nova cunhada por `verify` durante save em voo
(4C) é o elo que pode desfazer a garantia de escrita única. Suíte com `sshd` real isolado (casos 1–8
da SPEC-0004/0005) segue sem evidência de execução nesta máquina.
