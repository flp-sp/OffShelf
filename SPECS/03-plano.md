# 03 — Plano de implementação

Cada etapa abaixo é uma **unidade de versionamento**: termina com testes verdes e um commit
(ou poucos) feito pelo autor do projeto. Uma etapa não começa antes da anterior estar com o
critério de aceite cumprido.

Ordem escolhida: **Linux primeiro**, Windows por último reaproveitando o mesmo core.

| Etapa | Nome | Bloqueia |
|---|---|---|
| 0 | Bootstrap do repositório + validação empírica | todas |
| 1 | Descoberta do Steam + leitura do `shortcuts.vdf` | 2 |
| 2 | Escrita do `shortcuts.vdf` | 3 |
| 3 | Download e gravação das artes | 4 |
| 4 | UI Tauri + Svelte | 5 |
| 5 | Atalho no desktop (opcional) | 6 |
| 6 | Empacotamento e release Linux | 7 |
| 7 | Suporte a Windows | — |

---

## Etapa 0 — Bootstrap + validação empírica

**Objetivo:** matar todas as **[VALIDAR]** de `02-tecnico.md` antes de escrever qualquer código de
gravação, e deixar o esqueleto do projeto compilando.

**Trabalho**
1. `git init`, `.gitignore` (Rust + Node + Tauri), `rustfmt`/`clippy` configurados.
2. Workspace Rust com `crates/offshelf-core` e `src-tauri`; frontend Vite + Svelte 5 + TS.
3. Binário de inspeção **somente leitura** (`offshelf-core` + exemplo `dump-shortcuts`):
   - lê `loginusers.vdf` e resolve o usuário ativo;
   - lê `shortcuts.vdf` binário e imprime a árvore como texto;
   - lista `config/grid/` com dimensões de cada imagem.
4. **Ação do usuário (necessária):** no cliente Steam, adicionar manualmente um jogo não-Steam,
   definir artes custom (portrait, hero, logo, ícone) e depois fechar o Steam.
5. Rodar o `dump-shortcuts` contra esse `shortcuts.vdf` e contra a `grid/` resultante; anotar:
   nomes reais dos arquivos, dimensões, quais campos existem, valor de `appid`, e se o appid
   bate com `crc32(exe_lowercase + appname)`.
6. Salvar o arquivo como fixture anonimizada em `crates/offshelf-core/tests/fixtures/`.

**Critério de aceite**
- `cargo test` e `cargo clippy` sem warnings no workspace.
- `02-tecnico.md` atualizado: cada **[VALIDAR]** vira fato com evidência (ou muda de estratégia).
- Fixture real comitada.

**Commit sugerido:** `chore: bootstrap do workspace e dump de shortcuts para validação`

---

## Etapa 1 — Descoberta do Steam + leitura

**Objetivo:** localizar a instalação correta e ler `shortcuts.vdf` sem gravar nada.

**Trabalho**
- `paths::detect()` com candidatos nativo/Flatpak, validando por `config/loginusers.vdf`.
- `active_user()` com `AutoLogin` → `timestamp` → mtime, cada passo testado.
- Parser VDF texto (para `loginusers.vdf`) e **parser VDF binário** com tipos
  string/int32/float/pointer/color/uint64/end.
- `Shortcut` model com conversão para/de árvore VDF.
- Testes unitários com fixtures; teste de ida e volta (parse → serialize → parse == original).

**Critério de aceite**
- Em Linux nativo e em Flatpak simulado (diretório fake), a detecção retorna o caminho esperado.
- Round-trip do fixture real reproduz o arquivo byte a byte (ou diferença documentada).

**Commit sugerido:** `feat(core): descoberta do Steam e leitura de shortcuts.vdf`

---

## Etapa 2 — Escrita do `shortcuts.vdf`

**Objetivo:** criar uma entrada que o Steam aceite, com segurança de dados.

**Trabalho**
- `crc32` do appid com tratamento de sinal e teste contra o valor observado na Etapa 0.
- `library::add_or_update()`: backup com timestamp, escrita em `.tmp` + `rename`, reparse de
  validação, restauração automática em falha.
- Deduplicação por caminho de `Exe`; atualização preserva `appid`.
- Aviso de Steam em execução (detecção de processo) — não bloqueia.
- Comando CLI `add-shortcut` para testar sem UI.

**Critério de aceite**
- Atalho criado pelo CLI aparece na biblioteca do Steam após reiniciar o cliente.
- Adicionar duas vezes o mesmo executável mantém **uma** entrada.
- Teste automatizado: corromper a gravação de propósito e verificar restauração do backup.

**Commit sugerido:** `feat(core): escrita atômica de atalhos não-Steam na biblioteca`

---

## Etapa 3 — Artes

**Objetivo:** o jogo aparecer com capa, hero e logo na biblioteca.

**Trabalho**
- `steam_api`: `storesearch` + `appdetails`, com timeout, backoff em 429 e cache de sessão.
- `assets`: download das URLs conhecidas, `image` para recorte/conversão para os formatos
  definidos na Etapa 0, gravação via `.tmp` + `rename`.
- Regra de 404 → arte indisponível, sem abortar.
- Nome de arquivo a partir do appid calculado; não sobrescrever arte custom existente sem flag.
- CLI `add-shortcut --with-assets` com resumo do que foi gravado.

**Critério de aceite**
- Um jogo adicionado pelo CLI aparece com portrait, hero e logo corretos no cliente.
- Jogo sem hero na CDN ainda é adicionado, com aviso.
- Nenhuma arte sobrescrita quando já existia e a permissão não foi dada.

**Commit sugerido:** `feat(core): download e gravação das artes da biblioteca`

---

## Etapa 4 — UI Tauri + Svelte

**Objetivo:** o fluxo de `01-escopo.md` executável por interface.

**Trabalho**
- Comandos Tauri listados em `02-tecnico.md`, tipados e compartilhados com o frontend.
- Tela de busca (nome + AppID), lista com miniaturas, estado de carregando/erro.
- Tela de preview com as artes e checkboxes; formulário de nome/executável/opções de lançamento
  pré-preenchido a partir do jogo selecionado.
- Fluxo alternativo "não achei meu jogo": apenas nome + executável → atalho sem arte.
- Resultado: artes gravadas, avisos, e "reinicie o Steam" quando ele estava aberto.
- Confirmação antes de sobrescrever arte existente.

**Critério de aceite**
- Adicionar um jogo do zero pela UI em menos de 1 minuto, sem terminal.
- Erros do core aparecem como mensagem acionável, nunca como stack trace.
- `npm run check` e `cargo test` verdes.

**Commit sugerido:** `feat(ui): fluxo de busca, preview e adição à biblioteca`

---

## Etapa 5 — Atalho no desktop (opcional)

**Trabalho**
- Checkbox desmarcado por padrão na tela de adição.
- Linux: `.desktop` com `Exec=steam://rungameid/<appid>`, `chmod +x`, respeitando
  `XDG_DESKTOP_DIR` com fallback (`~/Desktop`, `~/Área de Trabalho`).
- Colisão de nome: sufixo incremental, sem sobrescrever.
- Falha aqui é aviso, nunca erro fatal.

**Critério de aceite**
- Com a opção marcada, o atalho abre o jogo **através do Steam** (overlay e horas funcionando).
- Com a opção desmarcada, nada é criado fora do diretório do Steam.

**Commit sugerido:** `feat: atalho opcional no desktop via steam://rungameid`

---

## Etapa 6 — Empacotamento e release Linux

**Trabalho**
- `tauri.conf.json` com identificador, ícones e versão alinhada ao `Cargo.toml`.
- Workflow de CI: `cargo test` + `clippy` + `npm run build` em push/PR.
- Workflow de release em tag `v*`: AppImage, `.deb`, `.tar.gz`.
- README com instalação, uso, limitações (sem assinatura, Deck em Desktop Mode, escopo de artes).
- Licença definida com o autor do projeto (não assumida).

**Critério de aceite**
- Baixar o artefato do release e usá-lo em máquina limpa sem instalar toolchain.

**Commit sugerido:** `build: pipeline de release Linux`

---

## Etapa 7 — Windows

**Trabalho**
- `paths`: `%ProgramFiles(x86)%\Steam` + `HKCU\Software\Valve\Steam\SteamPath` + `libraryfolders.vdf`.
- Normalização de caminho case-insensitive na deduplicação.
- Detecção de `steam.exe`.
- Atalho no desktop: `.url`/`.lnk` para `steam://rungameid/<appid>`.
- Instalador NSIS/MSI via `tauri-action` em `windows-latest`; aviso de SmartScreen no README.

**Critério de aceite**
- Fluxo completo validado em Windows 10/11 real, com o mesmo core sem `cfg` espalhado pela lógica.

**Commit sugerido:** `feat: suporte a Windows`

---

## Convenções

- **Commits**: um commit por etapa, mensagem no padrão acima (`tipo(escopo): descrição`).
  Commits intermediários são livres; a etapa só é considerada concluída com o critério de aceite.
- **Specs andam junto com o código**: qualquer descoberta que contrarie `02-tecnico.md` é
  corrigida na spec **no mesmo commit** da mudança de código.
- **Nada de suposição silenciosa**: se aparecer um comportamento não documentado, ele vira
  [VALIDAR] na spec antes de ser implementado.

## Progresso

- [ ] Etapa 0 — bootstrap + validação empírica
- [ ] Etapa 1 — descoberta + leitura
- [ ] Etapa 2 — escrita
- [ ] Etapa 3 — artes
- [ ] Etapa 4 — UI
- [ ] Etapa 5 — atalho no desktop
- [ ] Etapa 6 — release Linux
- [ ] Etapa 7 — Windows
