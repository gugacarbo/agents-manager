---
status: proposed
date: 2026-12-10
builds-on: [ADR-0001, ADR-0005, ADR-0007, ADR-0015, ADR-0017, ADR-0018]
superseded-by: null
deciders: []
---

# Armazenar coding plans em cofre SSH criptografado sem clone local

## Context and Problem

O usuário solicitou configurar seus Coding Plans em um computador, mantê-los em um ambiente SSH já
cadastrado e utilizá-los em outro computador lendo diretamente do host SSH, sem clonar o estado nem
as credenciais para o disco local.

Hoje cada provedor de Coding Plans persiste metadados no `data_dir()` XDG local e segredos na
própria máquina: `src-tauri/src/platon_accounts.rs` e `src-tauri/src/meta_accounts.rs` usam
`accounts.json` + Secret Service (`secret-tool`) ou variáveis de ambiente;
`src-tauri/src/openrouter_accounts.rs` usa `accounts.json` + Secret Service (`secret-tool`);
`src-tauri/src/codex_accounts.rs` usa `accounts.json` + diretórios `profiles/<id>/` passados via
`CODEX_HOME` ao `codex app-server`; e `crates/claude-accounts/` opera sobre snapshots do Claude
Desktop com tokens e cookies criptografados pela chave do keyring local. A Biblioteca compartilhada
já adota uma fonte única configurável `Local | Ssh` em `src-tauri/src/commands/library.rs` sobre
`crates/remote/src/remote_config.rs`, mas não armazena credenciais de autenticação nem criptografia
de ponta a ponta.

## Decision Drivers

- Manter zero cópia persistente de contas e segredos no disco local quando a fonte ativa for SSH.
- Proteger credenciais em repouso no host remoto com criptografia ponta-a-ponta (E2E) no cliente,
  tornando o arquivo remoto ilegível sem a passphrase do usuário.
- Reutilizar o transporte OpenSSH sem shell (`crates/remote/src/ssh.rs`) e escrita atômica com
  verificação de integridade (`crates/remote/src/remote_config.py`), mantendo execução 100% local
  sem serviços externos.
- Evitar perda silenciosa de dados quando dois computadores leem/atualizam o mesmo cofre (incluindo
  rotação automática de refresh tokens OAuth).
- Preservar a fronteira IPC tipada (`tauri-specta`) sem expor segredos ou passphrase ao WebView.

## Considered Options

### Option 1 — Push/Pull de arquivos JSON via SSH com clone local (menor mudança)

Copiar os arquivos `accounts.json` e credenciais entre o PC e o servidor SSH sob demanda, mantendo
cópia local em cada máquina.

**Pros:** reaproveita quase integralmente o armazenamento local existente de cada provedor e tolera
uso offline após o primeiro pull. **Cons:** viola o requisito de não clonar credenciais no disco
local; exige merge manual recorrente entre PCs; se salvo sem criptografia E2E no host SSH, expõe API
keys e tokens OAuth em texto puro.

### Option 2 — Cofre criptografado E2E no host SSH com estado somente em RAM e escrita serializada

Armazenar os Coding Plans em um único arquivo remoto criptografado no cliente com passphrase
(envelope `version: 1`, derivação **Argon2id**, cifra autenticada **XChaCha20-Poly1305** e limpeza
explícita de buffers sensíveis em memória, em Rust puro), carregado apenas em memória RAM no backend
enquanto a fonte ativa for SSH, usando novas operações fechadas em
`crates/remote/src/remote_config.py` com lock cooperativo (`flock`), verificação de
`expected_sha256` e diretório efêmero em memória (`XDG_RUNTIME_DIR`, `0o700`, fail-closed sem
fallback para `/tmp`) somente durante a execução de processos externos que exijam filesystem
(`codex app-server`).

**Pros:** garante fonte única da verdade sem clone local persistente; mantém o arquivo remoto opaco
mesmo em servidores compartilhados; reutiliza `SshTransport` e o padrão `Local | Ssh` da Biblioteca;
lock cooperativo + `expected_sha256` fecha a janela de corrida entre escritores concorrentes no
mesmo host. **Cons:** requer conectividade SSH para operar na fonte remota (sem modo offline);
adiciona estado de desbloqueio por passphrase na sessão; exige tratamento pontual para processos
externos que leem do filesystem (`codex app-server` via `XDG_RUNTIME_DIR` efêmero; troca de conta
ativa no Claude Desktop continua exigindo injeção pontual em `~/.config/Claude`).

### Option 3 — Serviço de sincronização em nuvem dedicado

Manter contas e credenciais em um backend HTTPS próprio ou serviço de terceiros.

**Pros:** dispensa SSH e centraliza resolução de conflitos no servidor. **Cons:** contraria a
arquitetura 100% local sem servidor remoto (`AGENTS.md`, `ADR-0005`) e amplia a superfície
operacional e de confiança.

## Decision

Adotar um cofre único criptografado ponta-a-ponta no host SSH (Option 2), usando envelope JSON
`version: 1` com **Argon2id** + **XChaCha20-Poly1305** e limpeza explícita de memória, configurado
como fonte alternativa `Local | Ssh` para Coding Plans e mantido exclusivamente em memória RAM no
cliente enquanto a fonte SSH estiver ativa.

Apenas o ponteiro de configuração da fonte (`coding-plans-source.json`, sem segredos) permanece no
`data_dir()` XDG local. Toda leitura e escrita do cofre atravessa `SshTransport` e operações
dedicadas em `crates/remote/src/remote_config.py` que criam diretórios pai do cofre com permissão
`0o700`, gravam o arquivo do cofre com `0o600`, recusam symlinks e serializam a verificação de
`expected_sha256` + `rename` atômico sob lock cooperativo (`flock` em um arquivo `.lock` irmão). No
eixo de acoplamento, a escrita é síncrona com compare-and-swap (CAS): em divergência de hash durante
uma edição ou refresh OAuth, o backend relê a versão remota, reaplica a mutação da conta afetada e
tenta gravar novamente antes de reportar conflito sem sobrescrever. Quando um binário local exigir
caminho em disco (`codex app-server` com `CODEX_HOME`), o backend materializa apenas os arquivos
mínimos de autenticação do perfil em um diretório temporário em `XDG_RUNTIME_DIR` (`0o700`,
fail-closed se indisponível, nunca usando `/tmp`), respeitando o limite de payload de
`remote_config.py` (`LIMIT = 1 MiB`), e remove o diretório ao término.

## Consequences

- **Positivas:** configurar contas em um PC torna-as imediatamente disponíveis em outro PC conectado
  ao mesmo ambiente SSH, sem clonar segredos em disco e sem expor credenciais em texto puro no host
  remoto.
- **Negativas:** a fonte SSH não funciona offline; a primeira leitura da sessão exige desbloquear o
  cofre com a passphrase; o workspace Rust passa a depender de crates auditadas em Rust puro
  (`argon2`, `chacha20poly1305` e limpeza explícita de memória) compatíveis com
  `unsafe_code = "forbid"`.
- **Obrigatório:** toda escrita no cofre remoto deve usar `flock` + `expected_sha256`, diretório pai
  `0o700` e arquivo `0o600`; passphrase e segredos descriptografados nunca podem cruzar o IPC para o
  WebView nem ser gravados em logs ou cache persistente local; buffers sensíveis em RAM devem ser
  limpos explicitamente ao travar o cofre, trocar a fonte para Local ou encerrar o app.
- **Proibido:** reutilizar o diretório da Biblioteca compartilhada em texto puro para armazenar
  credenciais de Coding Plans, fazer fallback de `CODEX_HOME` efêmero para `/tmp` em disco ou gravar
  snapshots do cofre SSH no `data_dir()` XDG local.

## Confirmation

```bash
# Testes criados na implementação da SPEC-0019 (no fechamento devem reportar > 0 testes)
cargo test -p agents-manager-remote coding_plans_vault # exit 0 — valida leitura/escrita atômica, flock, 0o700/0o600 e CAS por SHA-256
cargo test -p agents-manager coding_plans_vault        # exit 0 — valida Argon2id+XChaCha20-Poly1305, limpeza de memória, estado em RAM e fail-closed de XDG_RUNTIME_DIR
bun run check                                          # exit 0 — garante unsafe_code = "forbid" e lints do workspace
```

## Notes

Decisões de produto ainda em aberto (escopo de provedores na v1, opção de salvar passphrase no
Secret Service local, caminho remoto padrão, migração Local → SSH e política de atualização em
segundo plano) ficam registradas em `## Open questions` da `SPEC-0019` para deliberação do
proprietário antes da aceitação.
