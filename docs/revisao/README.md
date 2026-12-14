# Plano de revisão do Agents Manager

Divida a revisão por fluxo de uso, não por camada técnica. Cada grupo acompanha o comportamento da
interface ao Rust, à persistência e aos testes. Dentro do grupo, as trilhas abaixo podem rodar em
paralelo; uma pessoa fica responsável por consolidar os achados e verificar o cenário de integração.

**Base do mapeamento:** `origin/main` em `b4faae9` (`v0.10.1`). Antes de começar uma rodada,
registre o commit efetivamente revisado e use a mesma base em todas as trilhas. Este plano não
registra resultados de testes nem achados.

## 1. Agentes e adapters

**Referências:** `src/features/agents/`, `crates/adapters/`.

- **A — Claude Code:** descoberta da instalação, resolução de caminhos e arquivos reconhecidos.
- **B — Codex:** mesmos critérios, aplicados ao adapter do Codex.
- **C — Antigravity:** mesmos critérios, aplicados ao adapter do Antigravity.
- **D — Tela de Agentes:** listagem, atualização e estados vazios ou de erro.

**Integração:** conferir se uma instalação ausente, parcial ou inválida recebe na tela o mesmo
tratamento que o adapter comunica.

## 2. Projetos e editor de configurações

**Referências:** `src/features/projects/`, `src/features/configs/`, `src/features/diff/`,
`crates/core/`; SPEC-0001 e SPEC-0002.

- **A — Projetos e escopo:** cadastro de projetos e resolução dos alvos globais e por projeto.
- **B — Edição:** editores JSON/TOML, validação e formulários estruturados.
- **C — Revisão da mudança:** diff, confirmação e mascaramento de segredos na interface.
- **D — Escrita local:** preservação de conteúdo não alterado, concorrência, escrita atômica e
  backups no Rust.

**Integração:** abrir uma configuração de projeto, alterá-la externamente e tentar salvar. Conferir
se o app bloqueia a sobrescrita e se a configuração global permanece intocada.

## 3. Biblioteca e sincronização

**Referências:** `src/features/library/`, `crates/core/src/library.rs`; SPEC-0003 e SPEC-0012.

- **A — Catálogo e persistência:** organização da biblioteca e escolha da fonte local ou SSH.
- **B — Importação:** entrada de configurações de agentes locais e remotos.
- **C — Prévia:** seleção de alvos, mudanças previstas e conflitos.
- **D — Aplicação:** gravação nos alvos, resultado por alvo e estado de sincronização após sucesso
  ou falha.

**Integração:** importar, gerar a prévia e aplicar com uma falha em um dos alvos. Comparar o
resultado exibido com o que foi efetivamente gravado.

## 4. Ambientes SSH

**Referências:** `src/features/environments/`, `crates/remote/`, `src-tauri/src/commands/ssh.rs`,
`src-tauri/src/commands/remote.rs`; SPEC-0004 e SPEC-0005.

- **A — Ambientes:** cadastro, descoberta de aliases e seleção de destino.
- **B — Transporte:** conexão, tratamento de falhas e comunicação de erros aos consumidores.
- **C — Inspeção e edição remota:** identidade do arquivo, confirmação de escrita e resultado
  incerto.

**Integração:** simular a perda de conexão durante uma gravação. Conferir se o app distingue falha
confirmada de resultado desconhecido e não repete a escrita automaticamente.

## 5. Coding Plans

**Referências:** `src/features/coding-plans/`, `src/features/*-accounts/`, comandos IPC de contas e
`crates/claude-accounts/`.

- **A — Comportamento compartilhado:** tela unificada, favoritos, exibição de cotas e estados de
  carregamento, erro e conta desconectada.
- **B — Claude:** cadastro, autenticação e cotas; com capacidade adicional, separar troca de conta,
  rollback e importação de sessões em outra trilha.
- **C — Codex:** cadastro, perfis, autenticação e cotas.
- **D — Meta:** cadastro, autenticação e dados de uso ou limites disponíveis.
- **E — OpenRouter:** cadastro, autenticação e dados de uso ou limites disponíveis.
- **F — Platon:** cadastro, autenticação, consumo e limites.

**Integração:** conferir se uma conta favorita que perde autenticação tem um estado coerente na
página, na barra lateral e na bandeja, respeitando o que cada provedor consegue informar.

## 6. Shell desktop e preferências

**Referências:** `src/router.tsx`, `src/components/shell/`, `src/features/app-settings/`.

- **A — Navegação:** rotas, atalhos, foco, teclado e acessibilidade.
- **B — Preferências:** persistência, tema, idioma e aplicação das opções.
- **C — Integração desktop:** bandeja, janela e comportamento no sistema operacional.
- **D — Atualizador:** disponibilidade, progresso, falhas e instalação.

**Integração:** mudar uma preferência que afete a janela ou a bandeja, reiniciar o app desktop e
conferir se a opção persistida é reaplicada.

## 7. Fundação e entrega

**Referências:** `src/lib/ipc/`, `src-tauri/`, `scripts/`, `.github/workflows/`.

- **A — IPC:** contratos, validação de dados e bindings gerados.
- **B — Permissões:** capabilities do Tauri e fronteiras de acesso a arquivos e processos.
- **C — Testes e guardrails:** cobertura dos comportamentos críticos e verificações de arquitetura.
- **D — Entrega:** CI, empacotamento e release.

**Integração:** escolher um comando crítico e verificar se o contrato é validado, as permissões são
adequadas e o teste relevante roda no gate esperado.

## Como organizar as rodadas

1. **Comece pelo grupo 2.** Com quatro revisores, atribua uma trilha a cada um. Priorize o risco de
   sobrescrever arquivos reais.
2. **Revise SSH antes de Biblioteca.** SSH é responsável pelo transporte; Biblioteca revisa como o
   fluxo de sincronização reage às falhas desse transporte.
3. **Em Coding Plans, revise primeiro o comportamento comum** e depois distribua as trilhas por
   provedor.
4. **Defina quem cobre cada fronteira.** Editor cobre a confirmação exibida ao usuário; Fundação
   cobre o contrato IPC. Coding Plans cobre o significado do estado da conta; Shell cobre a
   interação com a bandeja. Registre um único achado para um problema na fronteira, reunindo as
   evidências dos dois lados.
5. **Feche com os fluxos que cruzam grupos:** projeto → editor; agente SSH → biblioteca →
   sincronização; conta favorita → barra lateral → bandeja.

Cada trilha entrega **escopo e exclusões**, **cenários verificados e não verificados**, **achados
com severidade e evidências** e **lacunas de teste**. A pessoa responsável pelo grupo consolida os
achados e registra o resultado do cenário de integração. Use arquivos de teste, perfis descartáveis
e ambientes controlados para edição, SSH e contas, sem depender das configurações e credenciais do
dia a dia.
