---
status: accepted
date: 2026-11-27
builds-on: [ADR-0006, ADR-0017]
# prettier-ignore
implemented-by: [crates/remote/src/ssh.rs, crates/remote/src/ssh_aliases.rs, src-tauri/src/commands/ssh.rs, src/features/environments/ConnectionForm.tsx, src/features/environments/RemoteInventoryPanel.tsx, src/features/environments/index.ts]
---

# Cadastrar e inspecionar ambientes SSH

## Goal

Cadastrar destinos SSH Linux e verificar se Claude Code e Codex estão disponíveis ali, sem misturar
esse inventário com o desktop. Esta entrega é utilizável sem o editor remoto.

## Flow

1. Em Settings → Environments, a lista exibe somente ambientes SSH cadastrados, com seus inventários
   e ações individuais, sem seleção de ambiente. O usuário pode adicionar um ambiente por alias do
   OpenSSH ou por host, usuário e porta.
2. No modo alias, o campo sugere nomes literais descobertos na configuração OpenSSH e permite
   digitar um alias manualmente. Falha de descoberta é informada sem bloquear a entrada manual.
3. O usuário pode testar a conexão sem gravar o cadastro. O resultado mostra o destino efetivo
   autenticado ou uma falha com orientação. Salvar mantém o cadastro no desktop.
4. O app carrega o inventário de cada cadastro na lista. O usuário pode atualizá-lo, editar o
   cadastro ou removê-lo sem modificar o servidor.

## Contract

- O cadastro guarda nome de exibição e um modo: alias ou host, usuário e porta (padrão 22). Não
  guarda senhas, passphrases ou chaves privadas. Autenticação interativa e aprovação de novas chaves
  de servidor acontecem fora do aplicativo, no OpenSSH.
- Detectado significa que `claude` ou `codex` está disponível como executável no `PATH` da sessão
  SSH não interativa ou em `~/.local/bin` na conta remota. A descoberta não executa os agentes e não
  verifica login, funcionamento ou instalação em outros diretórios.
- Só há conexão direta. Um destino que a configuração OpenSSH resolve por `ProxyJump` ou
  `ProxyCommand` não é suportado: o teste e o inventário falham antes de conectar, e a tela mostra
  um erro que nomeia a diretiva, diz que o app não a usa e orienta a removê-la para esse host ou a
  acessá-lo pelo OpenSSH fora do app.
- Resultados pertencem ao ambiente consultado. Alterar ou remover a conexão invalida resultados
  pendentes desse contexto. O inventário local existente não muda.

## Edge cases

| #   | Quando                                                                                    | O sistema deve                                                                                      |
| --- | ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| 1   | Alias ou cadastro manual válidos                                                          | Testar os dois formatos, mostrar host, conta e porta efetivos e manter o cadastro ao reabrir o app. |
| 2   | Campos faltantes, porta fora de 1–65535 ou entrada interpretável como opção SSH           | Recusar antes de iniciar a conexão.                                                                 |
| 3   | Cliente indisponível, autenticação recusada, chave desconhecida ou alterada, ou timeout   | Mostrar falha sem aceitar chaves automaticamente nem marcar os agentes como ausentes.               |
| 4   | Um ou ambos os executáveis não estão no `PATH` nem em `~/.local/bin`, ou a consulta falha | Mostrar o estado de cada agente e o limite da descoberta; falha de consulta não é ausência.         |
| 5   | O ambiente é alterado ou removido durante o carregamento                                  | Descartar a resposta antiga sem afetar os outros ambientes.                                         |
| 6   | A configuração não existe, inclui arquivos ou contém curingas e aliases duplicados        | Sugerir nomes literais únicos encontrados; ausência não impede entrada manual.                      |
| 7   | A leitura de aliases falha                                                                | Informar a falha e permitir digitar o alias manualmente.                                            |
| 8   | O destino é resolvido por `ProxyJump` ou `ProxyCommand`                                   | Recusar antes de conectar e mostrar o erro que nomeia a diretiva e explica que o app não a usa.     |

## Out of scope

Instalar agentes, provisionar hosts, oferecer terminal, gerir credenciais ou editar arquivos
remotos. O editor remoto da [SPEC-0005](0005-editar-configuracoes-globais-de-agentes-via-ssh.md) foi
removido.

## Open questions

Nenhuma para o contrato desta entrega.

## Definition of Done

Os runners abaixo já existem; adicionar as suítes nomeadas durante a implementação. Cada comando
precisa sair com código zero e executar os casos indicados, sem pulá-los. Usar OpenSSH com um
servidor Linux isolado e chaves e arquivos descartáveis, nunca hosts cadastrados pelo usuário.

```bash
cargo test -p agents-manager-remote --test ssh_aliases                 # caso 6
cargo test --workspace --test ssh_inventory                            # casos 1–4 e 8, incluindo os dois modos com OpenSSH real
bun run test:ts src/features/environments/EnvironmentSwitcher.test.tsx # casos 1–5
bun run test:ts src/features/app-settings/AppPreferencesMenu.test.tsx  # acesso pela seção Environments
```

## Human review

Conferir se ambiente ativo e erros de autenticação ou identidade ficam inequívocos na UI.

## Verification

Pendente de implementação e execução do DoD funcional.
