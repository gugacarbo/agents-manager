---
status: accepted
date: 2026-12-03
builds-on: [ADR-0001, ADR-0004, ADR-0005]
superseded-by: null
deciders: []
---

# Integrar contas do Codex pelo App Server com perfis isolados

## Context and Problem

O adapter do Codex gerencia configurações globais e por projeto. Monitorar várias contas do ChatGPT
exige manter sessões independentes e consultar as cotas de cada uma, inclusive quando o usuário está
usando outra conta no Codex Desktop ou na CLI.

O [Codex App Server](https://learn.chatgpt.com/docs/app-server) oferece login gerenciado,
identificação da sessão e leitura de cotas via protocolo JSON-RPC. No Codex CLI 0.162.1, a geração
local do esquema confirmou os métodos de conta e uma sessão via entrada e saída padrão respondeu a
`account/read` em um `CODEX_HOME` temporário sem login. O comportamento com duas contas autenticadas
integra a revisão humana da Spec.

## Decision Drivers

- Isolar credenciais, renovação de sessão e falhas por conta, preservando a sessão do Codex usada
  fora do Agents Manager.
- Manter o fluxo OAuth e a renovação de tokens sob responsabilidade do Codex.
- Restringir os dados enviados ao WebView aos resultados necessários para a tela.
- Usar o executável local e manter a fronteira IPC tipada definida na ADR-0001.

## Considered Options

### Option 1 — App Server com um diretório por conta

O backend executa `codex app-server` via `stdio` com um `CODEX_HOME` próprio para cada sessão
gerenciada.

**Vantagens.** O Codex controla a autenticação e a renovação dos tokens. Cada processo consulta uma
sessão independente por meio do protocolo documentado.

**Custos.** A instalação local precisa oferecer os métodos utilizados e o backend precisa gerenciar
o ciclo de vida dos processos e a compatibilidade do protocolo.

### Option 2 — Alternar snapshots no diretório padrão

Salvar o estado de autenticação de cada conta e restaurá-lo no diretório padrão antes de consultar
cotas, seguindo a ideia usada no switcher do Claude Desktop.

**Vantagem.** Opera sobre a instalação padrão do Codex.

**Custos.** A consulta passa a disputar a sessão com o Desktop e a CLI. Backups, restauração e
concorrência dependem dos detalhes do armazenamento de credenciais do Codex.

### Option 3 — Cliente OAuth e de cotas no Agents Manager

Implementar autenticação, armazenamento e renovação no backend do Agents Manager e consultar o
serviço de cotas diretamente.

**Vantagem.** Dispensa um subprocesso local por sessão consultada.

**Custos.** O Agents Manager passa a manipular tokens diretamente e a manter sua própria integração
com o serviço de autenticação e cotas.

## Decision

Adotar o Codex App Server local via `stdio`, gerenciado por um módulo Rust com um `CODEX_HOME`
privado por conta e acesso pela fronteira IPC tipada do Tauri.

## Consequences

- O Rust resolve o executável local e inicia o subprocesso sem shell, a partir de um diretório de
  trabalho controlado pelo app. A comunicação usa a inicialização do protocolo e os métodos de
  conta. O backend descarta credenciais de ambiente que poderiam prevalecer sobre a sessão do perfil
  e respeita as políticas de autenticação do Codex aplicáveis à máquina.
- A raiz de perfis fica no armazenamento de dados XDG privado da ADR-0005. Os diretórios têm
  permissão `0o700`. Quando o Codex usa armazenamento em arquivo, o arquivo de credenciais deve ter
  permissão `0o600`. O Codex controla a leitura, a escrita e a renovação das credenciais.
- O backend usa identificadores internos para endereçar perfis. A raiz privada é bloqueada no
  editor, na biblioteca, na sincronização e nos backups de configuração, inclusive por caminhos
  acessados via links simbólicos.
- Os DTOs de conta e cota contêm somente os campos necessários à interface. Credenciais e saída
  bruta do subprocesso ficam fora do IPC, dos logs e dos registros da aplicação. A exceção no fluxo
  de login é a URL temporária entregue para abrir a autenticação oficial.
- O suporte depende dos métodos expostos pela versão local do Codex. Falhas de inicialização e
  incompatibilidades do protocolo viram estados tipados da funcionalidade.

## Confirmation

```bash
cargo test --workspace     # exit 0 — integração do processo local, isolamento dos perfis e dos dados IPC
python3 scripts/docs-check # exit 0 — integridade CASA
```
