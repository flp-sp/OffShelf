# OffShelf
Sistema destinado a adicionar jogos não steam e adicionando capas e banners de forma automática, quando solicitados.

## Objetivo
Facilitar adição de jogos não steam no cliente local do usuário, buscando automáticamente pelos dados do jogo (cover, banner, screenshots... tudo que der pra por no steam) por meio do game ID da steam ou pelo nome do jogo.

O foco é a **entrada na biblioteca do launcher Steam** (capa larga, capa/portrait, hero e logo). O
ícone do atalho vai no campo `icon` do `shortcuts.vdf` (não há slot `_icon` em `config/grid/`), com
fallback para o ícone do executável. Atalho na Área de Trabalho é um extra opcional, não o produto.

## Stack (decidida)
App desktop **Tauri v2** com core em **Rust** e UI em **Svelte 5 + Vite + TypeScript**. Justificativa em `SPECS/00-stack.md`.

- Dados e artes: Steam Store API (`storesearch`, `appdetails`), `IStoreBrowseService/GetItems` e CDN
  `shared.akamai.steamstatic.com`.
- Sem backend, sem proxy, sem chave de API, sem SteamGridDB/IGDB.
- Alvos: Linux nativo, Flatpak/Steam Deck e Windows. **macOS fora do escopo.**
- Distribuição: open source, releases no GitHub (AppImage/deb/tar.gz e depois NSIS/MSI).
- GitHub Pages: apenas landing page. Não é o app.

## Decisões já tomadas — não reabrir sem pedido explícito
| Tema | Decisão |
|---|---|
| Escrita no Steam | Direta no `shortcuts.vdf` do usuário, com backup + escrita atômica + reparsing de validação |
| Usuário Steam | Seleção automática do usuário ativo (`AutoLogin` → `timestamp` → mtime); sem UI de escolha |
| Steam aberto | Grava mesmo assim e avisa que é preciso reiniciar o cliente; não bloqueia |
| Jogo fora do catálogo Steam | Cria o atalho **sem artes**, sem falhar |
| Atalho no desktop | Checkbox **desmarcado por padrão**, aponta para `steam://rungameid/<appid>`; pasta vinda de `user-dirs.dirs` (Linux) ou do registro/`USERPROFILE` (Windows) |
| Deduplicação | Pelo caminho normalizado do executável; entrada existente é atualizada, não duplicada |
| Ordem de entrega | Linux primeiro; Windows por último reaproveitando o mesmo core |

## Fatos verificados no ambiente (não são suposições)
- Steam nativo em `~/.local/share/Steam`; userdata `1329298900`; `config/shortcuts.vdf` (480 B); `config/grid/` vazia.
- `userdata/` é nomeado pelo **SteamID32**: `account_id = steam_id64 − 76561197960265728`
  (`76561199289564628` → `1329298900`). Não usar o SteamID64 de `loginusers.vdf` como caminho.
- `shortcuts.vdf` real: começa em `0x00 "shortcuts"\0`, chaves `"0"`, `"1"`, termina em `0x08 0x08`.
  Campos e tipos em `SPECS/02-tecnico.md` (D3). `Exe` vem com aspas literais no valor, `StartDir` sem.
- Fórmula do `appid`: **não é reproduzível** — testados crc32, crc32c, fnv1a, xxh32, murmur3 e
  md5/sha1/sha256 truncados sobre `(exe, nome)` em várias formas, sem nenhum acerto, inclusive numa
  entrada criada pelo próprio Steam. Decisão: o OffShelf **gera** o appid
  (`crc32(exe_minusculo+nome) | 0x80000000`) e o Steam o preserva (confirmado com entrada de
  terceiro). Escrita validada na Etapa 2.
- Nomes em `config/grid/` **confirmados** com arte custom: `<appid>.jpg`, `<appid>p.jpg`,
  `<appid>_hero.jpg` e `<appid>_logo.<ext>`; a extensão segue o arquivo enviado e o Steam não
  converte nem reescala. O fixture usou a mesma imagem 1332×850 nos quatro slots, então ele prova
  os nomes, não a proporção de cada slot. O JS do cliente (`steamui/library.js`) só conhece esses
  quatro sufixos: **não existe** `<appid>_icon.<ext>`.
- Ícone: vive no campo `icon` do atalho, como caminho livre. A API expõe `community_icon` (32×32
  JPEG em `cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/<appid>/<hash>.jpg`); o
  OffShelf grava `<appid>_icon.jpg` e aponta o campo para ele, caindo no caminho do executável se
  não houver ícone da Steam. `[VALIDAR]` se o cliente renderiza o JPEG 32×32 nesse campo.
- `config/loginusers.vdf` traz `AutoLogin` e `timestamp` por conta.
- CORS: `store.steampowered.com`, `steamcommunity.com/actions/SearchApps` e SteamGridDB **não** liberam
  `Access-Control-Allow-Origin`; a CDN de imagens da Steam libera `*`. Por isso todo HTTP é feito no Rust.
- Artes na CDN: parte dos jogos migrou da raiz para **subpastas com hash**. Ex.: 007 First Light
  (`store_appid 3768760`) tem `header.jpg`, `library_600x900.jpg` e `logo.png` na raiz em 404; os
  caminhos reais vêm de `IStoreBrowseService/GetItems` (`library_capsule`, `header`,
  `library_hero`). `library_logo` veio ausente ou `null` nos 8 jogos testados, e para o 007 não há
  logo em nenhum caminho alternativo testado (raiz, hosts antigos, `store.steamstatic.com`). O
  fallback continua sendo os nomes fixos `header.jpg`, `library_600x900.jpg`, `library_hero.jpg` e
  `logo.png` (que seguem válidos para jogos antigos). `library_hero_2x.jpg` **não** existe.
  Dimensões medidas: header 460×215; portrait base 300×450 (`_2x` 600×900); hero 1920×620; logo é
  PNG RGBA com dimensões variáveis; `community_icon` é JPEG 32×32.
- Toolchain presente: `cargo 1.99.1`, `node v22.23.1`, `webkit2gtk-4.1` 2.54.3.
- Escrita real validada em 2026-12-07: atalho gravado com o Steam fechado aparece na biblioteca e
  mantém o appid após abrir/fechar o cliente. Testes com `.sh` e `StartDir` preenchido persistiram;
  um teste com `/usr/bin/true` e `StartDir` vazio foi descartado pelo Steam (causa não isolada),
  por isso atalhos novos preenchem `StartDir` com a pasta do executável.
- Desktop: a pasta vem de `~/.config/user-dirs.dirs` — nesta máquina (KDE) `"$HOME/Área de
  trabalho"`, com o diretório existindo com esse nome; `~/Desktop` e `~/Área de Trabalho` **não**
  existem. `steam` está em `/usr/bin/steam` e `x-scheme-handler/steam` → `steam.desktop`. Um
  `.desktop` com `Exec=steam "steam://rungameid/<id>"` e modo `0755` passa em
  `desktop-file-validate` sem avisos; no KDE o bit de execução basta para lançar.

## Regras de trabalho
- **Não assumir nada.** Item marcado `[VALIDAR]` em `SPECS/02-tecnico.md` é hipótese: precisa ser provado
  contra um Steam real antes de virar código de escrita. Achado que contradiz a spec → corrigir a spec no mesmo commit.
- **Não fazer commits.** O autor do projeto commita ao término de cada etapa (`SPECS/03-plano.md`).
- Nunca sobrescrever arte custom existente do usuário sem confirmação explícita na UI.
- Nenhuma falha de arte ou de atalho de desktop pode abortar a operação principal de adicionar o jogo.
- Mensagens de erro em português e acionáveis; nada de stack trace para o usuário.
- O frontend não acessa disco, rede ou variáveis de ambiente — só `#[tauri::command]`.
- Fixtures com `shortcuts.vdf` reais devem ser anonimizadas antes de comitar.

## Estrutura planejada
```
crates/offshelf-core/   # lógica sem UI: paths, vdf (texto+binário), shortcut, library, steam_api, assets, desktop
src-tauri/              # casca Tauri + commands
src/                    # frontend Svelte 5
.github/workflows/      # CI (push/PR Linux+Windows) e builds manuais de artefatos Linux/Windows (Actions)
SPECS/                  # 00-stack, 01-escopo, 02-tecnico, 03-plano
```

## Estado atual
Etapas 0 a 3 **concluídas e commitadas** (`257e88a` código + `d43ff2e` docs; Etapa 3 validada
visualmente no cliente). A Etapa 4 (UI Tauri + Svelte) está **implementada e validada
automaticamente**, já com a correção de artes por `IStoreBrowseService` e o ícone no campo `icon`:
`npm run check` (0 erros/0 avisos), `npm run build`, `cargo test` (98 testes), `cargo clippy` e
`cargo build` do crate Tauri, além de boot do app em modo dev sem panic. A Etapa 5 (atalho no
desktop) também está **implementada e validada automaticamente**. A Etapa 6 (empacotamento e
release Linux) está **implementada e validada localmente**: identificador `dev.offshelf.desktop`,
bundles `deb`/AppImage construídos e inspecionados, CI e release workflows, README reescrito.
A Etapa 7 (Windows) está **implementada e validada automaticamente**: core compila para
`x86_64-pc-windows-gnu`, testes passam sob Wine, CI tem job `core-windows` e há workflow manual de
NSIS/MSI. Faltam as validações manuais (fluxo completo em Linux com capa portrait e ícone; abrir o
jogo pelo atalho do desktop; baixar o artefato do release em máquina limpa; rodar o fluxo completo
em Windows 10/11 real) e o commit do autor.
Existe:

- workspace Rust com `crates/offshelf-core` + `crates/offshelf-cli` (`cargo test` com 98 testes,
  `cargo clippy --all-targets -- -D warnings` e `cargo fmt --check` verdes);
- detecção do Steam (nativo/Flatpak/Windows) e usuário ativo, com conversão SteamID64 → SteamID32;
- parsers de VDF texto e binário **e** serializador binário com round-trip byte a byte comprovado
  contra a fixture real;
- modelo `Shortcut` tipado (18 campos + `extra` para chaves desconhecidas);
- `library::add_or_update`: backup UTC, `.tmp` + `rename`, reparse de validação, rollback
  automático, dedupe por `exe_key`, merge que preserva `appid`/configuração/campos desconhecidos,
  `StartDir` padrão na criação e detecção de Steam aberto apenas para aviso;
- `http`: transporte `ureq` + rustls com timeout (20s/10s), User-Agent, corpo limitado a 32 MiB e
  status HTTP como resposta (404/429 não viram exceção);
- `steam_api`: `storesearch` + `appdetails` + `store_assets` (`IStoreBrowseService/GetItems` com
  `include_assets`), cache de sessão, retry de 429 (até 3 tentativas, `Retry-After` ou backoff
  1s/2s limitado a 8s), URL montada por `asset_url_format` + `${FILENAME}` e `community_icon`;
- `assets`: quatro artes de grid + ícone, URLs resolvidas com fallback por campo, validação de
  formato/decodificação, `.tmp` + `rename`, preservação de arte existente sem `--overwrite-assets`
  e resultado independente por arte;
- `desktop`: atalho opcional `.desktop` no Linux (`steam "steam://rungameid/<appid>"`, com
  `xdg-open` e URI crua como alternativas; pasta por `XDG_DESKTOP_DIR`/`user-dirs.dirs`) e
  Internet Shortcut `.url` no Windows (`URL=steam://rungameid/<appid>`, `IconFile` só para
  `.ico`/`.exe`/`.dll`; pasta pelo registro `User Shell Folders\Desktop` ou
  `%USERPROFILE%\Desktop`); nome sem sobrescrita (`Nome (2).ext`), sanitização de caracteres
  inválidos/nomes reservados no Windows, modo `0755` no Linux, `.tmp` + `rename` e erro como aviso;
- empacotamento Linux validado localmente: `.deb` (`off-shelf`, `Depends: libwebkit2gtk-4.1-0,
  libgtk-3-0`) e AppImage (ELF estático, `--appimage-extract` OK) a partir de
  `src-tauri/tauri.conf.json` com identificador `dev.offshelf.desktop`; alvos por plataforma em
  `tauri.linux.conf.json` (`deb,appimage`) e `tauri.windows.conf.json` (`nsis,msi`);
  `.github/workflows/ci.yml` (fmt/clippy/test Linux + `core-windows` + frontend + crate Tauri) e
  workflows manuais `build-linux.yml`/`build-windows.yml` (`workflow_dispatch`: conferem a versão
  dos manifests, geram os pacotes e sobem como artefato do Actions para download; a publicação no
  menu Releases é manual);
- CLI `dump`, `add-shortcut` (com `--steam-appid`, `--with-assets` e `--overwrite-assets`; artes
  resolvidas por `IStoreBrowseService` com fallback) e resolução de nome por `storesearch` sem
  adivinhar em caso de ambiguidade;
- `src-tauri`: commands `detect_steam`, `search_games`, `game_details`, `preview_assets` e
  `add_shortcut`, com I/O e rede em `spawn_blocking`, `SteamApi` em `Arc` no estado Tauri e erros
  do core virando mensagem em português (`String`); `add_shortcut` resolve o appid antes de gravar
  (preserva o de uma entrada existente), baixa o ícone antes de `add_or_update` e aplica as quatro
  artes depois; cria o `.desktop`/`.url` quando `createDesktopShortcut` e devolve `desktopPath`; preview em
  `app_cache_dir()/preview/<appid>` servido pelo protocolo `asset`
  (`protocol-asset` + escopo `$APPCACHE/**`);
- `src/`: UI Svelte 5 com busca por nome/AppID, preview das quatro artes + ícone com checkboxes,
  formulário de atalho, checkbox de atalho no desktop (desmarcado), fluxo "sem artes", confirmação
  inline antes de sobrescrever arte e tela de resultado com a origem do ícone e o caminho do
  `.desktop`/`.url`; o frontend só chama os comandos Tauri (`src/lib/api.ts`), sem disco/rede/ambiente;
- fixtures reais anonimizadas em `crates/offshelf-core/tests/fixtures/`.

Todas as hipóteses da Etapa 0 foram resolvidas: appid é **gerado** pelo OffShelf
(`crc32(exe_minusculo+nome) | 0x80000000`) e os nomes de arte em `grid/` são
`<appid>.jpg`, `<appid>p.jpg`, `<appid>_hero.jpg` e `<appid>_logo.png` (o fixture tinha
`_logo.jpg` porque o placeholder era JPEG).

A CDN entrega a versão base do portrait em 300×450 (o `_2x` é 600×900) e o hero em 1920×620; o
OffShelf grava a base sem reescalar, como decidido na spec. A validação manual do 007 (`store_appid
3768760`) mostrou que os nomes fixos falham para jogos novos; por isso a Etapa 4 passou a resolver
as URLs por `IStoreBrowseService/GetItems`, mantendo os nomes fixos como fallback. O mesmo teste
mostrou que o ícone não tem slot no `grid/` e precisa do campo `icon`.

A conferência visual da Etapa 3 foi feita em 2026-12-07: o atalho de teste "Team Fortress 2"
(`appid` u32 `3393452850`) apareceu no cliente real com o banner correto. Os artefatos de teste
(atalho, artes `<appid>*` e o script `~/tf2-teste.sh`) não fazem parte do produto e podem ser
removidos da instalação real.

Etapas 4 a 7 só fecham após as validações manuais e o commit do autor: re-adicionar o 007 na UI do
Linux e conferir capa portrait, capa larga, hero e ícone após reiniciar o Steam; abrir o jogo pelo
atalho do desktop; baixar o artefato do release em máquina limpa; e rodar o fluxo completo em
Windows 10/11 real (descoberta do Steam, `.url`, `steam.exe` e aviso do SmartScreen). Não há etapa
seguinte planejada depois da Etapa 7 no v1.

## Specs
- `SPECS/00-stack.md` — decisão de stack e justificativas
- `SPECS/01-escopo.md` — escopo do v1, fluxos e não-objetivos
- `SPECS/02-tecnico.md` — detalhes técnicos; itens `[VALIDAR]` são hipóteses não confirmadas
- `SPECS/03-plano.md` — etapas de implementação e critérios de aceite

## Versionamento
Versionamento com git, eu faço os commits ao termino de cada etapa. As etapas estão em `SPECS/03-plano.md`
(uma etapa = uma unidade de versionamento) e o progresso é marcado no fim daquele arquivo.

> Ajude a criar as specs baseado no que eu lhe falar, não assuma nada
