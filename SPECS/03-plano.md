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
1. `.gitignore` (Rust + Node + Tauri), `rustfmt`/`clippy` configurados. ✅
2. Workspace Rust com `crates/offshelf-core` e `crates/offshelf-cli`. ✅
   (`src-tauri` e o frontend Svelte foram movidos para a Etapa 4: trazer UI para cá só faria todo
   `cargo test` compilar Tauri sem nenhuma validação em troca.)
3. Binário de inspeção **somente leitura** `offshelf dump`: ✅
   - lê `loginusers.vdf` e resolve o usuário ativo (com a conversão SteamID64 → SteamID32);
   - lê `shortcuts.vdf` binário e imprime a árvore, tipos e candidatos de `crc32` para o `appid`;
   - lista `config/grid/` com dimensões, sufixo e atalho correspondente.
4. **Ação do usuário (feita):** no cliente Steam, adicionar um jogo não-Steam **pelo próprio
   Steam** (não por instalador de terceiro), definir artes custom (capa larga, portrait, hero, logo)
   e fechar o Steam. ✅
5. Rodar `offshelf dump` de novo e conferir os nomes reais em `grid/` e as dimensões (D7).
   A fórmula do `appid` deixou de ser um bloqueio: ver decisão em `02-tecnico.md`.
6. Salvar `shortcuts.vdf` (anonimizado) como fixture em `crates/offshelf-core/tests/fixtures/`.

**Já validado** (ver "Descobertas da Etapa 0" em `02-tecnico.md`): formato binário, campos reais e
tipos, SteamID32 em `userdata/`, aspas em `Exe`, e que o Steam não recalcula o `appid`.
**Continua aberto**: apenas os nomes e dimensões de `config/grid/` (D7).

**Critério de aceite**
- `cargo test` e `cargo clippy --all-targets -- -D warnings` verdes no workspace. ✅
- `02-tecnico.md` atualizado: cada **[VALIDAR]** vira fato com evidência (ou muda de estratégia).
  Parcial: D1–D6 resolvidos (appid virou decisão de projeto), D7 pendente.
- Fixture real comitada. Pendente.

**Commit sugerido:** `chore: bootstrap do workspace e dump de shortcuts para validação`

---

## Etapa 1 — Descoberta do Steam + leitura

**Objetivo:** localizar a instalação correta e ler `shortcuts.vdf` sem gravar nada.

**Trabalho**
- `paths::detect()` com candidatos nativo/Flatpak, validando por `config/loginusers.vdf`. ✅
- `active_user()` com `AutoLogin` → `timestamp` → mtime, com conversão SteamID64 → SteamID32. ✅
- Parser VDF texto (para `loginusers.vdf`) e **parser VDF binário** com tipos
  string/int32/float/pointer/color/uint64/end. ✅
- `Shortcut` model tipado sobre a árvore VDF, com `from_object`/`to_object` e preservação de
  campos desconhecidos em `extra`. ✅
- **Serializador** `vdf::binary::to_bytes`, inverso do parser. ✅
  (Antecipado da Etapa 2 porque o critério de aceite desta etapa é o round-trip.)
- Teste de ida e volta contra a fixture real: `parse → to_bytes` reproduz os 787 bytes originais. ✅
- Detecção testada com Flatpak simulado e com nativo tendo precedência. ✅

**Critério de aceite**
- Em Linux nativo e em Flatpak simulado (diretório fake), a detecção retorna o caminho esperado. ✅
- Round-trip do fixture real reproduz o arquivo byte a byte. ✅ (787 B, sem diferença)

**Commit sugerido:** `feat(core): descoberta do Steam e leitura de shortcuts.vdf`

---

## Etapa 2 — Escrita do `shortcuts.vdf`

**Objetivo:** criar uma entrada que o Steam aceite, com segurança de dados.

**Trabalho**
- `appid` gerado pelo OffShelf: `crc32(exe_minusculo + nome) | 0x80000000` (decisão em
  `02-tecnico.md`), gravado como int32 e usado na forma não assinada nos nomes de `grid/`. ✅
- `library::add_or_update()`: backup com timestamp UTC, escrita em `.tmp` + `rename`, reparse de
  validação, restauração automática em falha. ✅
- Deduplicação por `exe_key` (caminho normalizado, symlinks resolvidos); atualização preserva
  `appid`, configuração e campos desconhecidos. ✅
- Aviso de Steam em execução (`/proc`) — não bloqueia. ✅
- Comando CLI `add-shortcut` para testar sem UI, com `--steam` para raiz alternativa. ✅
- Testes automatizados: criação, dedupe, appid preservado, atalhos pré-existentes intactos,
  backup, rollback (arquivo existente e inexistente), permissões, symlink, timestamp UTC,
  normalização de `exe_key` e preservação de campos desconhecidos. ✅

**Critério de aceite**
- Atalho criado pelo CLI aparece na biblioteca do Steam após reiniciar o cliente. ✅ (validado no
  Steam real em 2026-12-07)
- **O Steam mantém o appid gravado por nós** (não recalcula) depois de reiniciar. ✅ (validado no
  Steam real; o arquivo manteve o appid após abrir e fechar o cliente)
- Adicionar duas vezes o mesmo executável mantém **uma** entrada. ✅ (teste automatizado; no Steam
  real o atalho persistiu e o appid não mudou)
- Teste automatizado: corromper a gravação de propósito e verificar restauração do backup. ✅
- Round-trip do fixture real continua byte a byte depois de reescrever com o serializador. ✅
  (`add_or_update` serializa a árvore; fixture original de 787 B continua coberto na Etapa 1)

Nota empírica: um atalho de teste com `/usr/bin/true` e `StartDir` vazio foi descartado pelo Steam
ao encerrar; os testes com `.sh` e `StartDir` preenchido persistiram. A causa não foi isolada, então
atalhos novos preenchem `StartDir` com a pasta do executável por padrão.

**Commit sugerido:** `feat(core): escrita atômica de atalhos não-Steam na biblioteca`

---

## Etapa 3 — Artes

**Objetivo:** o jogo aparecer com capa, hero e logo na biblioteca.

**Trabalho**
- `http`: transporte `ureq` + rustls com timeout, User-Agent, limite de corpo e status HTTP sem
  virar exceção (404/429 chegam ao chamador). ✅
- `steam_api`: `storesearch` + `appdetails`, cache de sessão, retry de 429 com `Retry-After` e
  backoff exponencial. ✅
- `assets`: download das quatro URLs conhecidas, validação de formato/decodificação com `image`,
  gravação via `.tmp` + `rename`, sem recorte nem conversão. ✅
- Regra de 404 → arte indisponível, sem abortar as outras nem o atalho. ✅
- Nome de arquivo a partir do appid calculado; não sobrescrever arte custom sem
  `--overwrite-assets` (e, nesse caso, nem baixar antes de decidir). ✅
- CLI `add-shortcut --with-assets` com `--steam-appid` opcional, resolução de nome por
  `storesearch` e resumo por arte. ✅
- Testes automatizados com transporte fake: parsing, cache, retry/backoff, 404, no-overwrite,
  overwrite, nomes/URLs e imagem inválida. ✅

**Critério de aceite**
- Um jogo adicionado pelo CLI aparece com portrait, hero e logo corretos no cliente. ✅ (conferido
  no cliente real em 2026-12-07: o atalho "Team Fortress 2" apareceu com o banner correto)
- Jogo sem hero na CDN ainda é adicionado, com aviso. ✅ (teste com 404 simulado e execução com
  appid inexistente)
- Nenhuma arte sobrescrita quando já existia e a permissão não foi dada. ✅ (teste automatizado e
  execução real contra uma raiz Steam fake: mtime e conteúdo preservados, sem download)

**Validado em 2026-12-07** contra uma raiz Steam fake + CDN real, com o appid 440:

- as quatro artes foram gravadas em `config/grid/` como `<appid>.jpg` (460×215),
  `<appid>p.jpg` (300×450), `<appid>_hero.jpg` (1920×620) e `<appid>_logo.png` (RGBA);
- repetir o comando sem `--overwrite-assets` manteve as quatro (0 gravadas, 4 mantidas);
- `--overwrite-assets` regravou as quatro;
- appid inexistente (999999999) gravou o atalho e marcou as quatro artes como indisponíveis (404);
- nome sem correspondência na loja gravou o atalho sem artes e emitiu aviso;
- resolução por nome exato (`Team Fortress 2` → 440) funcionou sem `--steam-appid`.

**Validado no cliente real em 2026-12-07:** um atalho de teste ("Team Fortress 2", `appid` u32
`3393452850`) foi gravado na instalação real com as quatro artes e o Steam o exibiu com o banner
correto. As artes usaram os nomes `<appid>.jpg`, `<appid>p.jpg`, `<appid>_hero.jpg` e
`<appid>_logo.png`. Os artefatos de teste (atalho, artes e script) não fazem parte do produto e
podem ser removidos da instalação real depois da conferência.

> Nota histórica: até a Etapa 2, "nenhum teste deixou atalho ou arte na instalação real" descrevia
> o estado; a validação visual da Etapa 3 exigiu gravar um atalho de teste no cliente real.

**Commit sugerido:** `feat(core): download e gravação das artes da biblioteca`

---

## Etapa 4 — UI Tauri + Svelte

**Objetivo:** o fluxo de `01-escopo.md` executável por interface.

**Trabalho**
- Criar `src-tauri` (Tauri v2) e o frontend `src/` (Vite + Svelte 5 + TS), com os assets do ícone.
- Comandos Tauri listados em `02-tecnico.md`, tipados e compartilhados com o frontend.
- Tela de busca (nome + AppID), lista com miniaturas, estado de carregando/erro.
- Tela de preview com as artes e checkboxes; formulário de nome/executável/opções de lançamento
  pré-preenchido a partir do jogo selecionado.
- Fluxo alternativo "não achei meu jogo": apenas nome + executável → atalho sem arte.
- Resultado: artes gravadas, avisos, e "reinicie o Steam" quando ele estava aberto.
- Confirmação antes de sobrescrever arte existente.
- Artes resolvidas por `IStoreBrowseService/GetItems` (com fallback para os nomes fixos da CDN),
  incluindo capa portrait e capa larga de jogos com caminho em subpasta com hash.
- Ícone no campo `icon` do atalho via `community_icon` (32×32) e fallback para o executável;
  `[VALIDAR]` a renderização do JPEG no cliente real.

**Critério de aceite**
- Adicionar um jogo do zero pela UI em menos de 1 minuto, sem terminal.
- Erros do core aparecem como mensagem acionável, nunca como stack trace.
- `npm run check` e `cargo test` verdes.

**Validação manual pendente (D9/D10)**
- Re-adicionar o 007 First Light pela UI e, após reiniciar o Steam, conferir no cliente a capa
  larga (460×215), a capa portrait (300×450) e o hero (1920×620).
- O logo do 007 é **indisponível** em todas as origens testadas; o resultado deve mostrar
  "indisponível" para o logo e ainda assim concluir o atalho.
- Conferir se o campo `icon` renderiza o `<appid>_icon.jpg` (JPEG 32×32). Se não renderizar,
  decidir entre converter para PNG ou fixar o ícone do executável; nos dois casos a falha de
  ícone não pode abortar o atalho.

**Commit sugerido:** `feat(ui): fluxo de busca, preview e adição à biblioteca`

---

## Etapa 5 — Atalho no desktop (opcional)

**Trabalho**
- Checkbox desmarcado por padrão na tela de adição (já existia; deixou de ser `disabled`).
- Linux: `.desktop` com `Exec=steam "steam://rungameid/<appid>"` (fallback `xdg-open`, depois URI
  crua), `chmod 0755`, `Type=Application`.
- Pasta do desktop resolvida por `XDG_DESKTOP_DIR` → `~/.config/user-dirs.dirs` → `~/Desktop` /
  `~/Área de Trabalho` / `~/Área de trabalho` → `~/Desktop` criado (D11).
- Colisão de nome: sufixo incremental, sem sobrescrever.
- Falha aqui é aviso, nunca erro fatal.

**Critério de aceite**
- Com a opção marcada, o atalho abre o jogo **através do Steam** (overlay e horas funcionando).
- Com a opção desmarcada, nada é criado fora do diretório do Steam.

**Estado:** implementado (`desktop.rs` + `add_shortcut`/`desktopPath` + checkbox na UI). Verificado
automaticamente: 12 testes do módulo, arquivo real criado e removido em `~/Área de trabalho` com
`desktop-file-validate` sem avisos e modo `0755`. Falta o teste manual de clicar no atalho e ver o
jogo abrir pelo Steam.

**Commit sugerido:** `feat: atalho opcional no desktop via steam://rungameid`

---

## Etapa 6 — Empacotamento e release Linux

**Trabalho**
- `tauri.conf.json` com identificador, ícones e versão alinhada ao `Cargo.toml`.
- Workflow de CI: `cargo test` + `clippy` + `npm run build` em push/PR.
- Workflow manual (`workflow_dispatch`) que gera AppImage, `.deb`, `.tar.gz` e os disponibiliza como
  artefato do Actions para download; a publicação no menu Releases é manual.
- README com instalação, uso, limitações (sem assinatura, Deck em Desktop Mode, escopo de artes).
- Licença definida com o autor do projeto (não assumida).

**Critério de aceite**
- Baixar o artefato do release e usá-lo em máquina limpa sem instalar toolchain.

**Estado:** implementado e validado localmente. Identificador trocado para `dev.offshelf.desktop`
(o antigo terminava em `.app`), bundle com `targets = ["deb","appimage"]`, metadados e ícones.
`.github/workflows/ci.yml` (fmt/clippy/test + `npm run check`/`build` + checagem do crate Tauri) e
`.github/workflows/build-linux.yml` (manual, `workflow_dispatch`: confere a versão dos manifests,
gera AppImage/.deb/.tar.gz e sobe como artefato do Actions; a publicação no menu Releases é manual).
README reescrito. Construção real nesta máquina: `.deb` (`off-shelf`,
`Depends: libwebkit2gtk-4.1-0, libgtk-3-0`, `Categories=Game;`) e AppImage (ELF estático,
`--appimage-extract` OK e boot real em KDE/Wayland). Falta baixar o artefato do release em máquina
limpa (critério de aceite) e o commit do autor.

**Commit sugerido:** `build: pipeline de release Linux`

---

## Etapa 7 — Windows

**Trabalho**
- `paths`: `%ProgramFiles(x86)%\Steam` + `%ProgramFiles%\Steam` +
  `HKCU\Software\Valve\Steam\SteamPath` (fallback `InstallPath`); `libraryfolders.vdf` foi
  descartado por não influenciar onde o `shortcuts.vdf` mora.
- Normalização de caminho case-insensitive na deduplicação, com remoção do prefixo verbatim
  (`\\?\`) devolvido por `canonicalize`.
- Detecção de `steam.exe` com `tasklist /FI "IMAGENAME eq steam.exe" /NH`.
- Atalho no desktop: Internet Shortcut (`.url`) para `steam://rungameid/<appid>`, com `IconFile`
  aceitando `.ico`/`.exe`/`.dll`; `.lnk` adiado.
- Instalador NSIS/MSI via workflow manual em `windows-latest`
  (`.github/workflows/build-windows.yml`, sem publicar release); aviso de SmartScreen no README.
- `src-tauri/tauri.linux.conf.json` e `tauri.windows.conf.json` com os alvos por plataforma; job
  `core-windows` no CI.

**Critério de aceite**
- Fluxo completo validado em Windows 10/11 real, com o mesmo core sem `cfg` espalhado pela lógica.
  Compilação cruzada (`x86_64-pc-windows-gnu`) e testes sob Wine passam, mas **não substituem** a
  validação real: `.url`, `IconFile`, detecção de `steam.exe` e SmartScreen seguem `[VALIDAR]`.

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

- [x] Etapa 0 — bootstrap + validação empírica
- [x] Etapa 1 — descoberta + leitura
- [x] Etapa 2 — escrita
- [x] Etapa 3 — artes
- [ ] Etapa 4 — UI *(implementada e validada automaticamente: `npm run check`, `cargo test`,
  `cargo build` e boot do app; inclui a correção de artes por `IStoreBrowseService` e o ícone no
  campo `icon`; falta validar no cliente real a capa portrait, a capa larga e a renderização do
  ícone, além do commit do autor)*
- [ ] Etapa 5 — atalho no desktop *(implementado e validado automaticamente: 12 testes do módulo,
  `.desktop` real aceito por `desktop-file-validate`; falta o teste manual de abrir o jogo pelo
  atalho e o commit do autor)*
- [ ] Etapa 6 — release Linux *(implementado e validado localmente: identificador
  `dev.offshelf.desktop`, bundles `.deb`/AppImage construídos e inspecionados, CI e release
  workflows escritos, README atualizado; falta baixar o artefato do release em máquina limpa e o
  commit do autor)*
- [ ] Etapa 7 — Windows *(implementada e validada automaticamente: alvos e testes Windows compilam
  e passam sob Wine, `core-windows` no CI, `.url` e empacotamento NSIS/MSI escritos; falta o fluxo
  completo em Windows 10/11 real — `.url`, `IconFile`, `steam.exe` e SmartScreen — e o commit do
  autor)*
