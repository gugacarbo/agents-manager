---
status: accepted
date: 2026-12-10
builds-on: [ADR-0020]
# prettier-ignore
implemented-by: [src/lib/i18n/i18n.ts, src/lib/i18n/index.ts, src/@types/i18next.d.ts, src/locales/en/translation.json, src/locales/pt-BR/translation.json, src/features/app-settings/LanguageSetting.tsx]
---

# Internacionalizar a interface React com inglês e português brasileiro

> Shared conventions (error envelope, authorization, data access): `docs/context/CONVENTIONS.md`.
> This spec does not repeat them — it only deviates explicitly when needed.

## Goal

Permitir que o usuário veja a interface React inteira do app em inglês ou em português brasileiro,
escolha o idioma manualmente nas Preferências (com opção de seguir o sistema), troque o idioma sem
reiniciar o app — inclusive no menu React da bandeja — e tenha datas, números e buscas formatados no
idioma selecionado.

## Flow

1. O usuário abre o app. Sem preferência salva, vale o idioma do sistema quando detectado como
   pt-BR; nos demais casos, inglês.
2. O usuário abre Preferences → Language e escolhe System, English ou Português (Brasil).
3. A interface troca imediatamente, sem reiniciar, na janela principal e no menu React da bandeja, e
   a escolha fica salva para as próximas aberturas.
4. Os textos desenhados pelo sistema operacional (tooltips e menu da bandeja, nome do atalho de
   teclado no desktop) passam para o mesmo idioma, também sem reiniciar, e já aparecem corretos na
   próxima abertura, antes de qualquer janela carregar.
5. O usuário pode voltar a qualquer uma das opções a qualquer momento.

## Contract

- Idiomas suportados, empacotados no bundle: `en` (referência e fallback) e `pt-BR`. Nenhuma
  tradução é buscada por rede em runtime (ADR-0020).
- Toda string visível controlada pelo frontend — textos, `aria-label`, `placeholder`, `title`,
  toasts, mensagens de erro exibidas a partir do frontend, `alt` e conteúdo acessível — resolve por
  chave de tradução nos catálogos. Chave ausente em `pt-BR` usa o texto em inglês; nunca exibir a
  chave crua.
- Nomes próprios de produtos e serviços, caminhos de arquivo, identificadores técnicos, conteúdo
  gerado pelo usuário e valores de configuração exibidos como dado permanecem literais.
- A busca de Preferences casa texto visível no idioma selecionado e sinônimos de busca declarados no
  catálogo (por exemplo, termos em inglês continuam encontrando a seção quando a interface está em
  pt-BR), e nenhuma seção some por causa do idioma.
- Datas, horários, números e moedas exibidos pelo frontend são formatados no idioma selecionado
  (`Intl.*` com o locale resolvido do i18next); formatar não altera o valor, a moeda nem o instante
  exibido. O atributo `lang` do documento acompanha o idioma resolvido.
- Testes existentes que assertam textos em inglês continuam válidos: o catálogo `en` preserva a copy
  atual (incluindo o orçamento de texto de `docs/context/ui-guidelines.md`). Testes e stories fixam
  o idioma `en` por padrão na inicialização (setup compartilhado), de modo que o padrão "seguir o
  sistema" nunca torne a suíte dependente do idioma da máquina que a executa; cenários recuperam o
  pt-BR explicitamente.
- A preferência de idioma é persistida no `localStorage` em chave própria compartilhada entre as
  janelas — o mesmo mecanismo de `app-hotkeys` em `src/App.tsx:75,85` — e a troca é propagada para a
  outra janela sem reiniciar nenhuma das duas.
- Textos nativos: a interface informa ao backend o idioma **resolvido** (`en` ou `pt-BR`) pelo
  comando `set_native_language`, ao iniciar e a cada troca. O backend grava esse valor em
  `<diretório de dados>/language` e o usa na abertura seguinte; sem arquivo válido, usa o locale do
  sistema (`LC_ALL`, `LC_MESSAGES`, `LANG`: pt-BR quando corresponder; inglês caso contrário). São
  cobertos: tooltips dos ícones da bandeja (conta, sensores, carregando e trocando de conta),
  rótulos genéricos de cota, o menu nativo da bandeja e o nome do atalho global no GNOME. O nome do
  produto, nomes de contas e provedores e siglas (CPU, RAM, GPU, Swap) permanecem literais. A tabela
  de textos é própria do app, sem crate de i18n (ADR-0020).
- Esta entrega inclui criar o guard de i18n (acusar string visível fixa sem chave em `src/`) e
  ligá-lo ao conjunto executado por `bun run check:guards`; sem isso, esse comando passa sem exercer
  checagem alguma e a conformidade do ADR-0020 não é verificável.

## Edge cases

| #   | WHEN                                                       | THE SYSTEM SHALL                                                                       |
| --- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| 1   | Não há preferência salva e o idioma do sistema é pt-BR     | Abrir a interface em português brasileiro.                                             |
| 2   | Não há preferência salva e o idioma do sistema não é pt-BR | Abrir a interface em inglês (fallback).                                                |
| 3   | O usuário escolhe manualmente um idioma                    | Aplicar imediatamente nas duas janelas React e persistir a escolha.                    |
| 4   | O usuário escolhe a opção de seguir o sistema              | Usar o idioma detectado do sistema (pt-BR quando corresponder; inglês caso contrário). |
| 5   | Uma chave falta no catálogo `pt-BR`                        | Exibir o texto em inglês correspondente, nunca a chave crua.                           |
| 6   | A leitura da preferência salva falha ou está corrompida    | Usar o idioma padrão (sistema → fallback) sem impedir a abertura do app.               |
| 7   | O app é reiniciado após uma escolha manual                 | Restaurar a escolha salva, sem sobrescrever pela detecção do sistema.                  |
| 8   | O usuário busca nas Preferências em qualquer idioma        | Encontrar as seções pelo texto visível e pelos sinônimos declarados no catálogo.       |
| 9   | Uma data, número ou moeda é exibido em pt-BR               | Formatá-lo no idioma selecionado, preservando valor, moeda e instante.                 |
| 10  | O menu React da bandeja é aberto após a troca de idioma    | Exibir os textos no idioma resolvido, igual à janela principal.                        |
| 11  | O idioma é trocado com a bandeja visível                   | Atualizar tooltips e menu nativo sem reiniciar nem redesenhar ícones iguais.           |
| 12  | O app é aberto depois de uma troca de idioma               | Criar a bandeja já no idioma gravado pelo backend, antes de qualquer janela carregar.  |
| 13  | Não há idioma gravado, ou o arquivo é ilegível ou inválido | Usar o locale do sistema nos textos nativos (pt-BR ou inglês), sem impedir a abertura. |

## Out of scope

- Título da janela, `localization` do bundle e mensagens de erro IPC (`Result<_, String>`):
  permanecem em inglês; serão tratados em decisão própria quando houver enum tipado de erros. Sem
  issue criado — reabrir quando a fronteira IPC ganhar erros tipados (ver diagnóstico no ADR-0020).
- Novos idiomas além de `en` e `pt-BR`, download de traduções e serviços de tradução contínua.
- Conteúdo do usuário e de integrações externas (nomes de contas, projetos, mensagens de provedores)
  exibido como dado.

## Open questions

Nenhuma. Decisões do owner (2026-12-10): idioma inicial sem preferência salva segue o sistema (pt-BR
somente quando o sistema corresponder ao português brasileiro; inglês nos demais casos) e a
preferência é persistida no `localStorage`, compartilhada entre as janelas (ver Contract).

## Definition of Done

```bash
bun run test:ts                                               # exit 0 — casos 1–10: resolução, persistência, fallback de chave, busca, formatação e bandeja nos dois idiomas
cargo test -p agents-manager -- native_text tray_monitor_icon # exit 0 — casos 11–13: idioma gravado, locale do sistema e textos nativos
bun run check                                                 # exit 0 — tipos das chaves (tsc), lint e clippy
bun run check:guards                                          # exit 0 — guard de i18n: nenhuma string visível fixa sem chave em src/
bun run test:e2e                                              # exit 0 — interface nos dois idiomas + acessibilidade no Chromium
bun run build:web                                             # exit 0 — catálogos empacotados resolvem em build de produção
python3 scripts/docs-check                                    # exit 0 — integridade CASA
```

## Human review

- Revisão humana da tradução pt-BR (copy completa, orçamento de texto dos títulos em pt-BR) nos
  temas claro e escuro e em viewport estreito.
- Conferência visual da troca de idioma nas duas janelas React (principal e bandeja).

## Verification

Preencher no fechamento com os resultados das verificações.
