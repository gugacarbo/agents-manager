# Status da revisão paralela

**Veredito: concluída — 29 de 29 trilhas relatadas e consolidadas.**

- **Escopo:** as 29 trilhas dos sete grupos do [plano de revisão](README.md).
- **Base:** `origin/main` em `b4faae9` (`v0.10.1`). A alteração local em `Cargo.lock` ficou fora do
  escopo.
- **Modelo pedido:** Platon Pro (`platon/auto-pro`). As 29 tentativas falharam com o mesmo erro do
  provedor: _"Esta chave está bloqueada no Platon Inference"_ — bloqueio da chave, não da sessão.
  Nenhum relatório foi produzido com esse modelo.
- **Fallback aplicado:** as 29 trilhas foram redisparadas sem forçar o modelo (modelo padrão/herdado
  da sessão), em modo somente leitura. Todos os relatórios retornaram e foram consolidados por
  grupo, com deduplicação das causas raiz repetidas entre trilhas (anotadas nas seções de
  integração).

| Grupo                           | Trilhas | Arquivo                                                                  | Estado    |
| ------------------------------- | ------- | ------------------------------------------------------------------------ | --------- |
| 1. Agentes e adapters           | A–D     | [01-agentes-e-adapters.md](01-agentes-e-adapters.md)                     | Concluído |
| 2. Projetos e editor            | A–D     | [02-projetos-e-editor.md](02-projetos-e-editor.md)                       | Concluído |
| 3. Biblioteca e sincronização   | A–D     | [03-biblioteca-e-sincronizacao.md](03-biblioteca-e-sincronizacao.md)     | Concluído |
| 4. Ambientes SSH                | A–C     | [04-ambientes-ssh.md](04-ambientes-ssh.md)                               | Concluído |
| 5. Coding Plans                 | A–F     | [05-coding-plans.md](05-coding-plans.md)                                 | Concluído |
| 6. Shell desktop e preferências | A–D     | [06-shell-desktop-e-preferencias.md](06-shell-desktop-e-preferencias.md) | Concluído |
| 7. Fundação e entrega           | A–D     | [07-fundacao-e-entrega.md](07-fundacao-e-entrega.md)                     | Concluído |

**Resumo executivo:** nenhum BLOCKER. Achados HIGH concentrados nos grupos 2 (TOML inline
destrutivo, rename sobre symlink, JSON estruturado não cirúrgico, overwrite sem invalidação, segredo
novo não re-detectado, remoção impossível no Structured), 3 (prévia de Skill omite auxiliares; falha
ao persistir estado apaga resultado por alvo; `source_path` sem contenção), 5B (rollback de troca de
conta Claude parcial e silencioso), 6B/7A (preferência de cotas desligada não persiste) e 7D
(release sobre tip não testado; versão por tag global frágil). Os cenários de integração do plano
foram avaliados por leitura de código e testes existentes, **não executados em runtime** (sem sessão
gráfica, sem `sshd`, sem contas reais) — as lacunas estão registradas em cada arquivo.

Se o modelo Platon Pro for necessário, é preciso desbloquear ou trocar a chave no provedor e
redisparar as trilhas.
