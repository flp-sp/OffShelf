# 02 — Especificação técnica

> Convenção deste documento: itens marcados com **[VALIDAR]** são hipóteses que ainda **não**
> foram confirmadas contra um Steam real. Nenhum código de escrita deve ser fechado antes de
> resolver cada um deles na Etapa 0 (ver `03-plano.md`).

## Estrutura do repositório

```
Offshelf/
├── AGENTS.md
├── Cargo.toml                  # workspace Rust
├── SPECS/
│   ├── 00-stack.md
│   ├── 01-escopo.md
│   ├── 02-tecnico.md
│   └── 03-plano.md
├── crates/
│   ├── offshelf-core/          # biblioteca Rust: sem UI, testável isoladamente
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── paths.rs        # descoberta do Steam (nativo, Flatpak, Windows)
│   │   │   ├── appid.rs        # crc32 e candidatos de AppID de atalho
│   │   │   ├── grid.rs         # leitura de config/grid/ e nomes de arquivo
│   │   │   ├── vdf/            # VDF texto (leitura) e VDF binário (leitura + escrita)
│   │   │   ├── shortcut.rs     # modelo tipado de atalho (from_object/to_object) e parse_shortcuts
│   │   │   ├── library.rs      # "adicionar à biblioteca", backup, escrita atômica
│   │   │   ├── http.rs         # transporte GET (ureq + rustls), status sem virar erro
│   │   │   ├── steam_api.rs    # storesearch / appdetails, cache e retry 429
│   │   │   ├── assets.rs       # download e gravação das artes + ícone
│   │   │   └── desktop.rs      # atalho opcional no desktop (.desktop/.url)
│   │   └── tests/              # testes de integração + fixtures reais anonimizadas
│   └── offshelf-cli/           # binário `offshelf` (inspeção, add-shortcut e artes)
├── src-tauri/                  # (Etapa 4) casca Tauri + commands
├── src/                        # (Etapa 4) frontend Svelte 5
└── .github/workflows/          # (Etapa 6/7) CI, artefatos Linux e Windows (manuais)
```

Motivo do `crates/offshelf-core` separado: a lógica crítica (VDF, appid, escrita) precisa ser
testada por `cargo test` sem abrir janela, e é reaproveitada pelo Windows sem duplicação. O
`src-tauri` entra só na Etapa 4 para não arrastar dependências de UI em todo `cargo test`.

## Descobertas da Etapa 0

Fatos obtidos rodando `offshelf dump` contra a instalação real desta máquina (2026-12-07).

| # | Descoberta | Status |
|---|---|---|
| D1 | `userdata/` é nomeado pelo **SteamID32**, não pelo SteamID64 de `loginusers.vdf`. `76561199289564628` → `1329298900`, ou seja `account_id = steam_id64 − 76561197960265728` | **confirmado**; `paths.rs` já converte |
| D2 | O `shortcuts.vdf` real não traz `\x00\x00` de cabeçalho: começa em `0x00 "shortcuts"\0`, chaves `"0"`, `"1"`, e termina com `0x08 0x08` | **confirmado** pelo parser |
| D3 | Campos reais por entrada: `appid` (int32), `AppName`, `Exe`, `StartDir`, `icon`, `ShortcutPath`, `LaunchOptions`, `DevkitGameID`, `FlatpakAppID`, `sortas` (string), `IsHidden`, `AllowDesktopConfig`, `AllowOverlay`, `OpenVR`, `Devkit`, `DevkitOverrideAppID`, `LastPlayTime` (int32) e `tags` (objeto) | **confirmado** em 1 entrada |
| D4 | `Exe` é gravado **com aspas literais dentro da string** (`"\"/caminho/jogo.exe\""`), enquanto `StartDir` **não** tem aspas | **observado** nas duas entradas; implementação precisa tolerar os dois casos |
| D5 | O `appid` **não** é reproduzível por hash do par `(exe, nome)`. Testado em 2 entradas, uma delas criada pelo próprio Steam (`gta-vc.exe`, `appid -357265904` / u32 `3937701392`): crc32, crc32c, fnv1a, xxh32, murmur3 e md5/sha1/sha256 truncados, em UTF-8 e UTF-16, com/sem aspas, com barra invertida, com NUL, nas duas ordens e em 6 separadores — **nada bate** | gerador do Steam é **desconhecido**; não é necessário |
| D6 | O Steam **não recalcula** o `appid` de atalhos existentes: a entrada criada por instalador de terceiro (D5 anterior) persistiu com o appid que o instalador escolheu, e o Steam a indexou normalmente (`config/librarycache/3098460884.json`, com seção `customimage`) | **confirmado** — decisão de projeto abaixo |
| D7 | Os nomes em `config/grid/` são `<appid><sufixo>.<ext>`, com o appid na forma **não assinada**: `<appid>.jpg` (capa larga), `<appid>p.jpg` (portrait), `<appid>_hero.jpg`, `<appid>_logo.<ext>`. A extensão segue o arquivo enviado; o placeholder do fixture era JPEG, por isso apareceu `_logo.jpg` | **confirmado** |
| D8 | O Steam **não valida dimensão nem converte** a arte enviada (aceitou 1332×850 em todos os slots) e não gerou variantes `_2x` locais | **confirmado**; a CDN tem `_2x`, mas o cliente não cria `_2x` nem `_icon` |
| D9 | A CDN migrou parte das artes da raiz para **subpastas com hash** (ex.: 007 First Light, appid `3768760`: `header.jpg`, `library_600x900.jpg` e `logo.png` na raiz dão 404; o caminho real vem de `IStoreBrowseService/GetItems` em `asset_url_format` + `${FILENAME}`). `community_icon` também só aparece nessa API, como hash puro que existe apenas em `.jpg` | **confirmado** em 8 jogos (220, 400, 440, 620, 1091500, 1245620, 2358720, 367520, 3768760); `library_logo` veio ausente ou `null` em todos |
| D10 | Não existe caminho alternativo de **logo** para jogos como o 007: além de `library_logo` ausente, dão 404 `logo.png`/`logo_2x.png`/`library_logo.png` na raiz, o host antigo (`shared.akamai.steamstatic.com/steam/apps/...`), `cdn.cloudflare.steamstatic.com/steam/apps/...` e `store.steamstatic.com/public/images/apps/...`. O objeto `assets` do 007 traz `main_capsule`, `small_capsule`, `hero_capsule`, `page_background` e `edition_comparison`, mas nenhum logo | **confirmado** em 2026-12-07; logo fica indisponível sem fallback, sem falhar o atalho |
| D11 | A pasta do desktop vem de `~/.config/user-dirs.dirs`, não de `~/Desktop`: nesta máquina (KDE) é `"$HOME/Área de trabalho"`, com o diretório existindo com esse nome (o palpite `~/Área de Trabalho` não existe). `steam` está em `/usr/bin/steam` e `x-scheme-handler/steam` resolve para `steam.desktop`. Um `.desktop` com `Exec=steam "steam://rungameid/<id>"` e modo `0755` passa em `desktop-file-validate` sem avisos | **confirmado** em 2026-12-07, criando e removendo um arquivo de teste na pasta real |

### Consequência de D5 + D6

Como o appid armazenado é a fonte da verdade (o Steam não o regenera), **não precisamos reproduzir
o gerador do Steam**. O OffShelf gera o seu próprio appid — `crc32(exe_minusculo + nome) |
0x80000000`, estável e sem risco de colidir com appids reais da Steam — grava esse valor em
`appid` e usa o mesmo número, em forma não assinada, nos nomes de `config/grid/`.

Isso vira um teste explícito na Etapa 2: escrever um atalho com appid nosso, reiniciar o Steam e
verificar que (a) ele mantém o valor gravado e (b) encontra a arte pelo nome do arquivo.

Achado lateral útil para a Etapa 6: existe o campo `FlatpakAppID` em atalhos — é o que o Steam usa
para lançar jogos Flatpak, e vale preencher quando o executável vier de um app Flatpak.

## Descoberta do Steam

Detecção em ordem, primeira ocorrência válida vence:

| Plataforma | Candidatos |
|---|---|
| Linux | `~/.local/share/Steam`, `~/.steam/steam` (symlink), `$XDG_DATA_HOME/Steam` |
| Linux (Flatpak) | `~/.var/app/com.valvesoftware.Steam/.local/share/Steam` |
| Linux (Steam Deck) | idem Flatpak; `/home/deck/...` |
| Windows | `HKCU\Software\Valve\Steam\SteamPath` (ou `InstallPath`), `%ProgramFiles(x86)%\Steam`, `%ProgramFiles%\Steam` |
| Windows (biblioteca extra) | **não usado** — `libraryfolders.vdf` lista bibliotecas de jogos; o `shortcuts.vdf` fica no `userdata/` da instalação principal |

No Windows o registro vem primeiro porque é a pasta que o próprio Steam escolheu (inclusive fora de
`Program Files`, em outro disco). `libraryfolders.vdf` foi descartado: ele não influencia onde o
`shortcuts.vdf` mora.

Critério de validade: diretório existir **e** conter `config/loginusers.vdf` e `userdata/`.

Interface Rust:

```rust
pub struct SteamInstall { root: PathBuf, kind: InstallKind }
pub enum InstallKind { Native, Flatpak, Windows }

pub fn detect() -> Result<SteamInstall, Error>;
impl SteamInstall {
    pub fn from_root(root: impl Into<PathBuf>) -> Result<Self, Error>; // para testes e --steam
    pub fn read_login_users(&self) -> Result<Vec<SteamUser>, Error>;
    pub fn active_user(&self) -> Result<SteamUser, Error>;
    pub fn account_dir(&self, steam_id64: &str) -> Option<PathBuf>;   // SteamID64 → userdata/<id>
    pub fn user_config_dir(&self, user: &SteamUser) -> PathBuf;       // .../<account_id>/config
    pub fn shortcuts_path(&self, user: &SteamUser) -> PathBuf;
    pub fn grid_dir(&self, user: &SteamUser) -> PathBuf;
}
```

## Seleção do usuário ativo

`<steam>/config/loginusers.vdf` é VDF **em texto** e, no ambiente verificado, tem a forma:

```
"users"
{
    "76561198…"
    {
        "AccountName"   "…"
        "PersonaName"   "flp"
        "AutoLogin"     "1"
        "timestamp"     "1796640655"
    }
}
```

Algoritmo:
1. Parsear `loginusers.vdf`; ignorar contas sem diretório correspondente em `userdata/`.
2. Escolher conta com `AutoLogin == "1"`; empate ou ausência da chave: maior `timestamp`.
3. Converter **SteamID64 → SteamID32** para chegar ao diretório: `account_id = steam_id64 − 76561197960265728` (D1).
4. Fallback: subdiretório de `<userdata>/` com mtime mais recente.
5. Se nada for encontrado → erro explícito "não foi possível determinar o usuário ativo".

## `shortcuts.vdf`

- Localização: `<steam>/userdata/<account_id>/config/shortcuts.vdf`, onde `<account_id>` é o
  **SteamID32** (D1), não o SteamID64 de `loginusers.vdf`.
- Formato: **VDF binário** (type-tagged). Começa com `0x00` + `"shortcuts\0"`; cada atalho é
  `0x00` + `"0\0"`, `"1\0"`, …; o arquivo termina com `0x08` (fim do objeto) + `0x08` (fim de
  arquivo). **Confirmado (D2)** e coberto por teste.
- Campos por entrada, com os tipos observados (D3):

  | Campo | Tipo |
  |---|---|
  | `appid` | int32 |
  | `AppName`, `Exe`, `StartDir`, `icon`, `ShortcutPath`, `LaunchOptions`, `DevkitGameID`, `FlatpakAppID`, `sortas` | string |
  | `IsHidden`, `AllowDesktopConfig`, `AllowOverlay`, `OpenVR`, `Devkit`, `DevkitOverrideAppID`, `LastPlayTime` | int32 |
  | `tags` | objeto (vazio por padrão) |

- `Exe` é gravado com **aspas literais dentro da string** (`"\"/caminho/jogo.exe\""`) e `StartDir`
  sem aspas (D4). O parser e o escritor precisam aceitar os dois casos; o cálculo de appid deve
  remover as aspas antes de hashear.

### AppID do atalho não-Steam

Decisão (**D5 + D6**): o OffShelf **gera** o appid em vez de tentar adivinhar o do Steam.

```
appid_u32 = crc32(exe_em_minusculas + nome) | 0x80000000
appid_int32 = appid_u32 as i32            // sempre negativo, como o Steam grava
nome_no_grid = appid_u32                  // forma não assinada
```

Motivos:
- o gerador do Steam é desconhecido (não é nenhum dos hashes comuns testados);
- o Steam não recalcula o valor ao carregar, então um appid escrito por nós é preservado — já
  observado com uma entrada de terceiro;
- o bit mais alto ligado garante que nunca colidimos com um appid real da loja;
- o valor é reprodutível a partir de `(exe, nome)`, o que mantém a operação idempotente.

**Validação obrigatória na Etapa 2** (não assumir): gravar um atalho com appid nosso, reiniciar o
Steam e verificar que o valor gravado é mantido e que a arte é encontrada pelo nome do arquivo.

**Resultado real (2026-12-07):** com o Steam **fechado**, o `add-shortcut` gravou o atalho; ao abrir
o cliente ele apareceu na biblioteca, e após um ciclo completo de abrir e fechar o Steam o arquivo
continuou com o mesmo tamanho/mtime e o **appid permaneceu igual** ao gravado. Os testes com um
executável `.sh` e `StartDir` preenchido persistiram. Um primeiro teste com `/usr/bin/true` e
`StartDir` vazio **foi descartado pelo Steam no encerramento** — a causa exata não foi isolada
(pode ser o executável sem extensão ou o `StartDir` vazio). Por segurança, atalhos novos passam a
preencher `StartDir` com a pasta do executável, como a UI do Steam faz. O arquivo real foi
restaurado ao estado anterior depois do teste; nenhum atalho de teste ficou na biblioteca.

### Modelo `Shortcut`

`shortcut.rs` dá tipo aos 18 campos observados, na mesma ordem em que o Steam grava, e preserva
qualquer chave desconhecida em `extra` (para não perder dados de versões futuras do cliente):

```rust
pub struct Shortcut {
    pub appid: i32,
    pub app_name: String,
    pub exe: String,              // com aspas literais; use exe_path() para o caminho limpo
    pub start_dir: String,
    pub icon: String,
    pub shortcut_path: String,
    pub launch_options: String,
    pub is_hidden: i32,
    pub allow_desktop_config: i32,
    pub allow_overlay: i32,
    pub open_vr: i32,
    pub devkit: i32,
    pub devkit_game_id: String,
    pub devkit_override_appid: i32,
    pub last_play_time: i32,
    pub flatpak_app_id: String,
    pub sort_as: String,          // chave "sortas" no arquivo
    pub tags: IndexMap<String, String>,
    pub extra: Object,
}

impl Shortcut {
    pub fn new(name, exe) -> Self;                 // padrões do Steam (D3), appid = 0
    pub fn with_generated_appid(self) -> Self;     // só ao criar; nunca ao atualizar
    pub fn from_object(&Object) -> Result<Self>;
    pub fn to_object(&self) -> Object;
    pub fn exe_path(&self) -> &str;
    pub fn appid_u32(&self) -> u32;
}
pub fn parse_shortcuts(bytes: &[u8]) -> Result<Vec<Shortcut>>;
pub fn quote_exe(path: &str) -> String;

// vdf::binary
pub fn to_bytes(value: &Value) -> Vec<u8>;         // inverso de parse; round-trip byte a byte
```

### Escrita segura (obrigatória)

Implementada em `library::add_or_update()`:

1. Ler o arquivo atual; ausente e 0 bytes são casos válidos (lista vazia de atalhos).
2. Copiar para `shortcuts.vdf.bak-YYYYMMDD-HHMMSS` (UTC) ao lado do original. Se o nome já existir,
   acrescentar `-1`, `-2`, … para nunca sobrescrever um backup anterior.
3. Serializar VDF binário com a entrada nova/atualizada.
4. Gravar em `shortcuts.vdf.tmp` no **mesmo diretório** e `rename()` sobre o original (atômico no
   mesmo filesystem). No Unix, as permissões do arquivo original são copiadas para o `.tmp` antes
   do `rename` (o `shortcuts.vdf` real vem com modo de execução).
5. Reabrir o arquivo gravado, reparsear e conferir que a entrada esperada existe com o `appid` e o
   `Exe` normalizado esperados. Se falhar, restaurar os bytes originais (ou remover o arquivo, se
   ele não existia antes) e devolver `Error::ValidationRolledBack`; se a própria restauração
   falhar, `Error::ValidationRestoreFailed` com o caminho do backup para recuperação manual.

### Idempotência

Chave de deduplicação (`library::exe_key`): caminho do `Exe` sem aspas, absoluto (`Path::is_absolute`
em vez de testar `/`), com symlinks resolvidos quando o arquivo existe, separadores normalizados
para `/`, sem `/` final e case-insensitive no Windows. No Windows o prefixo verbatim `\\?\` que
`canonicalize` devolve é removido, para o caminho canonicalizado e o fallback não gerarem chaves
diferentes para o mesmo arquivo.

Atalho já existente com o mesmo `Exe` → `Action::Updated`, mantendo o `appid` original (portanto as
artes já baixadas) e os campos de configuração. A entrada nova só recebe `appid` gerado
(`crc32(exe_minusculo+nome) | 0x80000000`) quando é criada (`Action::Created`).

Regras de merge ao atualizar:

| Campo | Regra |
|---|---|
| `AppName`, `LaunchOptions` | sempre atualizados |
| `StartDir`, `icon`, `FlatpakAppID`, `sortas` | atualizados só quando vêm não vazios |
| `appid`, `IsHidden`, `AllowOverlay`, `tags`, demais flags | preservados |
| chaves desconhecidas (`extra`) | preservadas e acrescentadas, nunca descartadas |

Ao **criar** uma entrada sem `StartDir`, ele é preenchido com a pasta do executável e separador
final (ex.: `/jogos/sub/Jogo.exe` → `/jogos/sub/`), como a UI do Steam faz. Isso só vale na
criação: numa atualização, `StartDir` vazio no pedido preserva o valor existente.

### Aviso de Steam aberto

`library::steam_running()` é específico por plataforma: no Linux varre `/proc` procurando `comm`
igual a `steam`, `steamwebhelper` ou `steam.sh`; no Windows roda
`tasklist /FI "IMAGENAME eq steam.exe" /NH` e procura `steam.exe` na saída. Serve **apenas para
avisar** que é preciso reiniciar o cliente; a gravação acontece do mesmo jeito. Se o comando de
detecção falhar, a função devolve `false` (sem falso positivo e sem erro).

### CLI `add-shortcut`

```
offshelf add-shortcut --name <nome> --exe <caminho> [--start-dir <dir>] \
                      [--launch-options <args>] [--steam-appid <id>] \
                      [--with-assets] [--overwrite-assets] [--steam <raiz>]
```

Cria ou atualiza o atalho do usuário ativo e imprime ação, appid (com e sem sinal), caminho do
arquivo, backup e os nomes de arte esperados em `config/grid/`. `--steam` aponta para uma raiz
alternativa, usado para testar contra uma cópia sem tocar na instalação real.

Com `--with-assets`, resolve as URLs por `IStoreBrowseService/GetItems` (fallback para os nomes
fixos), baixa as quatro artes depois de gravar o atalho e imprime o resultado de cada uma. O CLI
não aplica o ícone no campo `icon`; isso é exclusivo do fluxo da UI. `--steam-appid` informa o
appid da loja; sem ele, o nome é resolvido por `storesearch` (regras acima). `--overwrite-assets`
substitui artes existentes; sem a flag, elas são preservadas. Falha de arte (inclusive não achar o
jogo ou ambiguidade) é aviso, nunca erro fatal: o atalho permanece.

## Artes em `config/grid/`

**Confirmado (D7)** pelo fixture e conferido na CDN em 2026-12-07:

| Arte | Arquivo local | Origem na CDN (campo da API; fallback fixo) | Dimensão da origem (medida) |
|---|---|---|---|
| Capa larga (grid) | `<appid>.jpg` | `assets.header`; fallback `header.jpg` | 460×215 |
| Portrait / capa da biblioteca | `<appid>p.jpg` | `assets.library_capsule` (`library_600x900.jpg` ou `<hash>/library_capsule.jpg`); fallback `library_600x900.jpg` | 300×450 |
| Hero (fundo) | `<appid>_hero.jpg` | `assets.library_hero`; fallback `library_hero.jpg` | 1920×620 |
| Logo | `<appid>_logo.png` | `assets.library_logo` (ausente ou `null` nos testes); fallback `logo.png` | PNG RGBA; dimensões variam (640×98, 640×360, 4731×1018, …) |
| Ícone do atalho | `<appid>_icon.jpg` (não lido do `grid/`) | `assets.community_icon` (hash; só `.jpg`); sem fallback fixo | JPEG 32×32 |

As dimensões foram medidas em appids de épocas diferentes (220, 400, 440, 620, 1091500, 1245620,
2358720, 367520) e foram as mesmas para todos. O sufixo `600x900` no nome da origem não indica a
dimensão do arquivo base: é a variante `_2x` que tem 600×900.

A URL real de cada arte é montada por `data_request.include_assets=true` →
`assets.asset_url_format` com `${FILENAME}` substituído pelo nome que a própria API devolve (ex.:
`steam/apps/3768760/${FILENAME}?t=1796125511` + `1159a6…/library_600x900.jpg`). O prefixo é
`https://shared.akamai.steamstatic.com/store_item_assets/`. O `community_icon` fica em
`https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/<store_appid>/<hash>.jpg`.
Cada campo é independente: se a API falhar ou não trouxer o campo, aquela arte cai no nome fixo.

Regras derivadas da observação:
- `appid` no nome do arquivo é o **não assinado** (`3937701392`), o mesmo número do `appid` int32.
- A extensão segue o arquivo enviado — o Steam não converte formato (D8). O OffShelf usa a
  extensão da origem: `.jpg` para capa/portrait/hero e `.png` para logo (alfa). O fixture tem
  `_logo.jpg` apenas porque o placeholder aplicado pela UI era JPEG.
- O Steam não valida dimensão e não gera variantes: gravamos o arquivo **como vem da CDN**, sem
  recorte nem reescala. Se algum dia for preciso reescalar, é decisão de produto, não requisito do
  Steam.
- `<appid>p` é o **portrait**; o sufixo vem depois dos dígitos, sem separador. Os outros usam `_`.
- O fixture usou a **mesma imagem 1332×850** nos quatro slots, então ele prova os nomes e que o
  Steam aceita dimensões arbitrárias, mas não serve para inferir a proporção de cada slot.

### Ícone do atalho

- O cliente Steam só lê **quatro sufixos** em `config/grid/`: `""`, `p`, `_hero` e `_logo`
  (confirmado em `steamui/library.js`). **Não existe** `<appid>_icon.<ext>` no grid.
- O ícone vive no campo `icon` do `shortcuts.vdf`, um caminho livre para um arquivo de imagem.
- O OffShelf tenta o `community_icon` da API (JPEG 32×32), grava `<appid>_icon.jpg` em `grid/`
  (fora dos quatro nomes que o cliente lê) e aponta o campo `icon` para esse arquivo.
- Sem `community_icon`, ou se o download falhar, o campo `icon` aponta para o **próprio
  executável** do jogo (o cliente extrai o ícone do binário).
- Um `icon` já preenchido no atalho é **preservado**, salvo `overwriteAssets=true`.
- `[VALIDAR]` Se o cliente renderiza um JPEG 32×32 no campo `icon` ainda não foi confirmado no
  cliente real. Se não renderizar, a decisão fica entre converter para PNG ou fixar o ícone do
  executável; falha de ícone nunca aborta o atalho.

Fora do v1:
- Variantes `_2x`: a CDN tem `library_600x900_2x.jpg` (600×900), mas o Steam não cria `_2x` local e
  o v1 grava só a versão base (300×450) — o cliente escala.

## Steam Store API

Sem chave, sem CORS (chamadas feitas no Rust).

| Uso | Endpoint | Parâmetros |
|---|---|---|
| Busca por nome | `https://store.steampowered.com/api/storesearch/` | `term`, `l=portuguese`, `cc=BR` |
| Detalhes | `https://store.steampowered.com/api/appdetails` | `appids=<id>`, `l=portuguese`, `cc=BR` |
| Artes da biblioteca e ícone | `https://api.steampowered.com/IStoreBrowseService/GetItems/v1/` | `input_json` com `ids:[{"appid":<id>}]`, `context` (`language`, `country_code`) e `data_request.include_assets=true` |

Campos usados de `storesearch`: `id`, `name`, `type` (sempre `"app"`), `tiny_image`.
Campos usados de `appdetails`: `type`, `name`, `steam_appid`, `short_description`, `developers`,
`publishers`, `genres`, `release_date`, `header_image`, `capsule_image`.

`IStoreBrowseService` é uma API **interna** do cliente: oficial, sem chave e sem CORS, mas não
documentada — pode mudar sem aviso. Por isso o OffShelf trata cada campo como opcional e cai nos
nomes fixos da CDN (`header.jpg`, `library_600x900.jpg`, `library_hero.jpg`, `logo.png`). Campos
usados de `response.store_items[].assets`: `asset_url_format`, `header`, `library_capsule`,
`library_hero`, `library_logo`, `community_icon`. Um appid sem item ou um JSON inválido vira erro
para o chamador; a UI e o comando de adicionar tratam esse erro como "usar fallback", nunca como
falha do atalho.

A resposta de `appdetails` é um objeto indexado pelo appid, com `success` e `data`. Um
`success: false` significa appid inválido ou jogo fora da loja — vira erro acionável, não lista
vazia.

Regras:
- `type == "game"` é aceito sem aviso; `dlc`, `demo` e outros tipos são aceitos com aviso no CLI.
- Cache em memória durante a sessão: buscas (inclusive as vazias) por termo normalizado e detalhes
  bem-sucedidos por appid. Falhas não entram no cache.
- HTTP 429: até 3 tentativas no total. Respeita `Retry-After` inteiro (segundos); sem o cabeçalho,
  backoff exponencial de 1s e 2s, limitado a 8s. Se continuar 429, o erro pede para aguardar e
  tentar de novo.
- Timeout de 20s por requisição e 10s de conexão; `User-Agent: OffShelf/<versão>`; corpo limitado
  a 32 MiB.
- `cc`/`l` são fixos (`BR`/`portuguese`) no v1; tornar configurável fica para depois.
- Status HTTP **não** vira erro no transporte: 404 e 429 chegam como resposta para o chamador
  decidir. Apenas falha de rede/TLS/timeout vira `Error::Api`.

### Resolução de nome no CLI

`add-shortcut --with-assets` sem `--steam-appid` busca o nome em `storesearch`:

1. nome exato, sem diferenciar caixa, vence;
2. se houver um único resultado, ele é usado;
3. com vários resultados e sem nome exato, o CLI **não adivinha**: lista até 6 candidatos e pede
   `--steam-appid <id>`.

Qualquer falha nessa resolução (rede, nenhum resultado, ambiguidade) é **aviso**: o atalho já foi
criado e continua válido sem artes.

## Download das artes

Base: `https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/<appid>/<arquivo>`

Arquivos usados pelo OffShelf: `header.jpg`, `library_600x900.jpg`, `library_hero.jpg`,
`logo.png`. Também existem na CDN `library_600x900_2x.jpg` e `capsule_616x353.jpg`; confirmado como
**inexistente** `library_hero_2x.jpg`.

O appid da URL é o **da loja**; o nome local usa o **appid do atalho**. `assets::plans(store_appid,
target_appid)` gera os quatro planos (`AssetPlan { kind, url, file_name }`).

Regras:
- Cada arte tem resultado independente: `Saved { bytes }`, `SkippedExisting` ou
  `Unavailable { reason }`. 404, falha de rede, status fora de 2xx, imagem inválida ou erro local de
  escrita viram `Unavailable`; nunca abortam as outras artes nem a criação do atalho.
- Sem permissão de sobrescrita, se o destino já existe o arquivo **nem é baixado**: arte custom do
  usuário é preservada.
- Com `--overwrite-assets`, substitui via `.tmp` + `rename` no mesmo diretório.
- Antes do `rename`, valida o formato esperado (`image::guess_format`) e decodifica a imagem com a
  crate `image`; uma página HTML com status 200 é rejeitada. Não há recorte, reescala nem conversão.
- `config/grid/` é criado se não existir; falha de criação também vira `Unavailable` por arte.
- O CLI imprime uma linha por arte e um resumo (`gravada`, `mantida`, `indisponível`); qualquer
  arte indisponível gera aviso, mas o comando termina com sucesso.

## Atalho no desktop (opcional, desmarcado)

Destino: `steam://rungameid/<appid_nao_assinado>` — preserva overlay e contagem de horas e não
depende do caminho do executável.

| Plataforma | Implementação |
|---|---|
| Linux | arquivo `.desktop` na pasta do desktop resolvida abaixo, `chmod +x`, `Type=Application` |
| Windows | Internet Shortcut (`.url`) na pasta do desktop resolvida abaixo; `IconFile` aponta para `.ico`/`.exe`/`.dll` |

O `.lnk` nativo foi adiado: exigiria COM/crate `windows` e não acrescenta nada ao requisito de abrir
`steam://rungameid/<appid>`. O `.url` é texto puro e o Explorer o entrega ao handler do esquema Steam.

### Pasta de destino (D11)

`XDG_DESKTOP_DIR` **não** é uma variável de ambiente do XDG: quem a define é
`~/.config/user-dirs.dirs`, escrita por `xdg-user-dirs-update`. Nesta máquina (KDE) o valor é
`"$HOME/Área de trabalho"` — **não** `~/Desktop` — e o diretório existe com esse nome; `xdg-user-dir
DESKTOP` confirma. Por isso a ordem é:

1. `XDG_DESKTOP_DIR` exportado no ambiente, se for absoluto (precedência explícita do usuário);
2. `XDG_DESKTOP_DIR` de `~/.config/user-dirs.dirs`, aceitando `"$HOME/…"` e `"/absoluto"`;
3. `~/Desktop`, `~/Área de Trabalho` ou `~/Área de trabalho` — o primeiro que **existir**;
4. `~/Desktop` (criado).

No **Windows** a pasta vem de
`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders\Desktop`, o valor que o
Explorer usa (cobre perfil redirecionado/OneDrive); `%VAR%` é expandido. Se o valor não existir ou
não for absoluto, cai para `%USERPROFILE%\Desktop`. A pasta escolhida é criada com `create_dir_all`
quando falta; sem `USERPROFILE`, o erro é acionável e vira aviso.

### Conteúdo e lançador (Linux)

```
[Desktop Entry]
Type=Application
Version=1.0
Name=<nome exibido>
Comment=Jogo não-Steam adicionado pelo OffShelf
Exec=steam "steam://rungameid/<appid>"
Icon=<arquivo de imagem, quando existe>
Terminal=false
Categories=Game;
StartupNotify=false
```

A linha `Exec` não usa a URI crua como programa (`Exec=steam://…`): o primeiro token de `Exec` é
tratado como executável, então dependeria do ambiente resolver a URI sozinho. O escolhido é
`steam "steam://…"` quando `steam` está no `PATH` (confirmado nesta máquina: `/usr/bin/steam`),
depois `xdg-open "steam://…"`, e só então a URI crua. O handler `x-scheme-handler/steam` aponta para
`steam.desktop` aqui, o que confirma o esquema registrado.

`Icon=` só aparece quando o ícone é um arquivo de imagem (`png/jpg/jpeg/webp/ico/svg`); o campo
`icon` do atalho pode apontar para o próprio `.exe`, e um binário não serve como ícone no Linux.

### Conteúdo (Windows)

```
[InternetShortcut]
URL=steam://rungameid/<appid>
IconFile=<.ico|.exe|.dll, quando existe>
IconIndex=0
```

`IconFile` só entra quando o ícone é `.ico`, `.exe` ou `.dll`; o `community_icon` da Steam é JPEG
32×32 e não serve nesse campo, então o atalho cai para o ícone do próprio executável. O campo `icon`
do atalho continua apontando para o JPEG (ícone da biblioteca do Steam); são coisas separadas. As
linhas usam CRLF.

### Regras

- Nome do arquivo derivado do nome exibido, com `/`, `\` e caracteres de controle trocados por `-`,
  limite de 80 caracteres e queda para `Jogo` se sobrar vazio. No Windows os caracteres proibidos
  (`<>:"|?*`) também viram `-` e nomes de dispositivo reservados (`CON`, `NUL`, `COM1`…) recebem `_`
  na frente.
- **Nunca sobrescreve**: colisão vira `Nome (2).desktop`/`Nome (2).url`, `Nome (3)…` (até 99).
- Escrita via `.tmp` + `rename`; no Linux o `0o755` é aplicado antes do `rename` para o desktop
  confiar no arquivo.
- `[VALIDAR]` No GNOME o lançamento pode exigir "Allow Launching" (metadado `metadata::trusted` do
  GVFS). O OffShelf não executa `gio`; o teste foi feito em KDE, onde o bit de execução basta.
- `[VALIDAR]` Em Flatpak/Steam Deck o sandbox precisa de permissão de escrita na pasta do desktop e
  `steam` pode não estar no `PATH` de dentro do sandbox; nesse caso o lançador cai para `xdg-open`
  ou para a URI crua. Nada disso foi testado em Flatpak ainda.
- `[VALIDAR]` No Windows o `.url` abre a URI pelo handler do Steam e o `.exe` funciona como
  `IconFile`; o comportamento precisa ser confirmado em Windows 10/11 real. O `.lnk` fica para uma
  etapa futura, se necessário.
- Nunca falhar a operação principal por causa disso: erro no atalho é reportado como aviso separado
  e a entrada na biblioteca permanece.

## Detecção de Steam em execução

- Linux: `steam`, `steamwebhelper` ou `steam.sh` em `/proc/*/comm`.
- Windows: `steam.exe`, via `tasklist /FI "IMAGENAME eq steam.exe" /NH`.
- Efeito: apenas um aviso na UI ("reinicie o Steam para ver o jogo"). **Não** bloqueia a gravação;
  falha do comando de detecção resulta em `false`.

## Modelo de erros do core

```rust
pub enum Error {
    SteamNotFound { searched: String },
    ActiveUserNotFound { userdata: PathBuf },
    Read { path: PathBuf, source: io::Error },
    List { path: PathBuf, source: io::Error },
    CreateDir { path: PathBuf, source: io::Error },
    DesktopUnknown { reason: String },
    Write { path: PathBuf, source: io::Error },
    ValidationRolledBack { path: PathBuf, reason: String },
    ValidationRestoreFailed { path: PathBuf, backup: PathBuf, reason: String, restore: String },
    Vdf { message: String },
    InvalidShortcut { message: String },
    Api { url: String, message: String },
    InvalidImage { path: PathBuf, message: String },
    GameNotFound { query: String },
    AmbiguousGame { query: String, candidates: String },
}
```

Cada erro precisa de mensagem acionável em português; nada de "erro desconhecido". Arte
indisponível **não** é erro fatal: vira `AssetStatus::Unavailable`, porque a operação principal
(atalho) já foi concluída.

## Superfície Tauri (`#[tauri::command]`)

Os comandos são a **única** ponte entre a UI e o sistema: o frontend não lê disco, rede nem
variáveis de ambiente. Todos rodam I/O e rede em `spawn_blocking`, para não travar a thread da UI,
e devolvem `Result<_, String>` com a mensagem em português já pronta (`Display` de `Error`); o
stack trace nunca chega à tela.

| Comando | Entrada | Saída |
|---|---|---|
| `detect_steam` | — | `{ found, path, kind, persona, accountName, steamRunning, error }` |
| `search_games` | `query` | `{ appid, name, tinyImage }[]` |
| `game_details` | `appid` | `{ appid, name, kind, description, developers[], publishers[], genres[], releaseDate, headerImage, capsuleImage, assets[{ kind, label, url }] }` (inclui `icon` quando a API o expõe) |
| `preview_assets` | `appid` (AppID da loja) | `{ kind, label, url, path, width, height, available, reason }[]` (quatro artes + ícone quando disponível) |
| `add_shortcut` | `{ storeAppid?, name, exe, startDir?, launchOptions?, assets[], overwriteAssets, createDesktopShortcut }` | `{ action, appid, appidU32, shortcutsPath, backupPath, steamRunning, storeAppid, storeName, assets[{ kind, label, fileName, status, bytes, reason }], warnings[], iconSource, iconPath, desktopPath }` |

Detalhes do contrato:

- `preview_assets` resolve as URLs por `IStoreBrowseService/GetItems` e baixa para
  `app_cache_dir()/preview/<store_appid>/`, nomeadas pelo AppID **da loja**, as quatro artes e o
  ícone quando a API o traz; devolve caminho local + dimensões. O preview é descartável: a pasta é
  limpa a cada chamada. A UI renderiza via protocolo `asset` (`convertFileSrc`), com escopo
  `$APPCACHE/**` e feature `protocol-asset` no crate `tauri`.
- `add_shortcut` resolve o AppID do atalho **antes** de gravar: uma entrada existente preserva o
  appid; uma nova usa o appid gerado (`crc32(exe_minusculo+nome) | 0x80000000`). O ícone é baixado
  antes de `library::add_or_update` para poder preencher o campo `icon`; depois da gravação, baixa
  as artes selecionadas para `config/grid/`, nomeadas por `entry.appid_u32()`. O `store_appid` é
  usado para resolver CDN e metadados; `storeName` é o nome da loja.
- Ordem do ícone: preserva um `icon` existente quando `overwriteAssets=false`; senão tenta o
  `community_icon` (grava `<appid>_icon.jpg`); se não houver ou falhar, usa o caminho do
  executável. `iconSource` é `preserved`, `steam`, `executable` ou `none`.
- `status` de cada arte é `saved`, `skipped` (já existia e `overwriteAssets=false`) ou
  `unavailable`. Falha de arte entra em `warnings` e **não** aborta o atalho.
- `createDesktopShortcut` cria, **depois** da gravação e das artes, o `.desktop` com
  `desktop::create` (`DesktopEnv::from_system` resolve pasta e lançador). O caminho criado volta em
  `desktopPath`; qualquer erro vira aviso e `desktopPath` fica `null`. Só usa `Icon=` quando o
  arquivo do ícone é imagem; o caminho do executável nunca é usado como ícone do `.desktop`.
- `steamRunning`/`warnings` carregam o aviso de "reinicie o Steam"; a gravação não é bloqueada.

### Fluxo da UI (`src/App.svelte`)

1. **Busca**: nome via `search_games` ou AppID digitado direto (`game_details`).
2. **Preview**: `game_details` + `preview_assets`; checkboxes das quatro artes + ícone; formulário
   de nome, executável, `StartDir` e opções de lançamento pré-preenchido.
3. **Enviar**: `add_shortcut` com `overwriteAssets=false`.
4. **Confirmação de sobrescrita**: se alguma arte voltar `skipped`, a UI mostra confirmação inline e
   **só então** repete `add_shortcut` com `overwriteAssets=true` (ou mantém as atuais).
5. **Manual**: "não achei meu jogo" envia `storeAppid=null` e `assets=[]` → atalho sem artes.
6. **Resultado**: ação (`created`/`updated`), AppIDs, caminho do backup, status por arte, origem do
   ícone (`iconSource`/`iconPath`), caminho do atalho no desktop (`desktopPath`, quando criado) e
   "reinicie o Steam" quando aplicável.

## Empacotamento e release

Fatos verificados em 2026-12-07 construindo localmente com `npm run tauri -- build --debug`. Os
comandos acima geram o binário do app em `src-tauri/target/<perfil>/offshelf-app` e os pacotes em
`src-tauri/target/<perfil>/bundle/`.

### Identificador e metadados

- `identifier`: **`dev.offshelf.desktop`**. O valor anterior (`dev.offshelf.app`) dispara aviso do
  Tauri porque termina em `.app` (extensão de bundle macOS); trocar cedo evita migração de
  `app_cache_dir` depois.
- `productName` = `OffShelf`; o binário empacotado chama-se `offshelf-app` (nome do crate
  `offshelf-app`), e é esse o `Exec` do `.desktop` instalado.
- Versão única em `src-tauri/tauri.conf.json` e no `[workspace.package]` do `Cargo.toml`; o
  release confere as duas contra a tag.
- Bundle: alvos por plataforma em arquivos de override — `src-tauri/tauri.linux.conf.json`
  (`["deb","appimage"]`) e `src-tauri/tauri.windows.conf.json` (`["nsis","msi"]`); a base
  `tauri.conf.json` não declara `targets`, então cada build usa o override do SO. `category = "Game"`,
  `shortDescription`, `longDescription`, `homepage` e `publisher` preenchidos; ícones de
  32/128/256/512/1024 px mais `icon.png`/`icon.ico`.
- Licença `GPL-2.0-only` nos manifests e em `LICENSE` (não é assumida no release: o texto já está
  versionado).

### Pacotes Linux

| Artefato | Nome gerado | Observações |
|---|---|---|
| Debian | `OffShelf_<versão>_amd64.deb` | pacote **`off-shelf`**; `Depends: libwebkit2gtk-4.1-0, libgtk-3-0`; instala `/usr/bin/offshelf-app`, `/usr/share/applications/OffShelf.desktop`, ícone em `hicolor/512x512/apps` e libs específicas em `/usr/lib/OffShelf/` |
| AppImage | `OffShelf_<versão>_amd64.AppImage` | ELF x86-64 empacotado com `linuxdeploy`; AppDir embutido com `AppRun` e `OffShelf.desktop`; `--appimage-extract` funciona e, nesta máquina (KDE/Wayland), abriu e permaneceu rodando |
| tar.gz | `offshelf-<tag>-linux-x86_64.tar.gz` | montado no workflow com o binário `offshelf-app` renomeado para `offshelf` + `README.md` + `LICENSE` |

O `.deb` é o formato de instalação recomendado; o AppImage serve para teste sem instalar. O tar.gz
é conveniência (binário solto). **Nenhum binário é assinado** — o README avisa.

O `.desktop` do pacote herda do `tauri.conf.json`: `Categories=Game;`, `Icon=offshelf-app`,
`Exec=offshelf-app` e `StartupWMClass=offshelf-app`.

### Pacotes Windows

| Artefato | Nome gerado | Observações |
|---|---|---|
| NSIS | `OffShelf_<versão>_x64-setup.exe` | instalador por usuário; WebView2 é baixado pelo instalador quando ausente |
| MSI | `OffShelf_<versão>_x64_en-US.msi` | instalador WiX para ambientes gerenciados |

Os dois são gerados no `windows-latest` a partir de `tauri.windows.conf.json`. **Nenhum binário é
assinado**; como o executável não tem assinatura de código, o Windows SmartScreen pode exibir
"Windows protegeu o seu PC" na primeira execução. O README explica como prosseguir
("Mais informações" → "Executar assim mesmo") e registra a limitação. Assinatura de código não
está no escopo do v1.

### CI

`.github/workflows/ci.yml` roda em `push` para `main`, `pull_request` e `workflow_dispatch`, com
cache de Cargo e `npm`:

- **core**: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --all-targets`.
- **core-windows**: o mesmo core em `windows-latest` (fmt, clippy e testes), para exercitar de fato
  os ramos `#[cfg(windows)]` da descoberta do Steam, da deduplicação e do atalho `.url`.
- **frontend**: `npm ci`, `npm run check`, `npm run build`.
- **app**: instala `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `patchelf`; roda
  `cargo fmt --check` e `cargo clippy --all-targets -- -D warnings` dentro de `src-tauri`.

### Geração dos artefatos Linux (build manual no Actions)

`.github/workflows/build-linux.yml` é **manual** (`workflow_dispatch`): o botão **Run workflow**
gera os pacotes e os disponibiliza para download. Ele **não** publica release — a publicação no
menu **Releases** é feita à mão pelo autor. Isso evita o workflow disparar de novo quando a tag é
criada pela interface.

1. Instala as dependências de sistema e o Node 22; `npm ci`.
2. **Confere a versão**: `tauri.conf.json` e `[workspace.package]` do `Cargo.toml` precisam ter o
   mesmo valor; divergência aborta com `::error::`. A versão vira o nome do tar.gz e do artefato.
3. `npm run tauri -- build --bundles appimage,deb` (perfil release, `ubuntu-22.04`).
4. Monta o `tar.gz` a partir de `src-tauri/target/release/offshelf-app`, reúne AppImage, `.deb` e
   `.tar.gz` em `artifacts/` e gera `SHA256SUMS`.
5. Sobe tudo como artefato do Actions (`actions/upload-artifact@v4`, retenção de 30 dias) e escreve
   os checksums no resumo do run.

O download do artefato vem em um zip (`offshelf-linux-<versão>.zip`) com os arquivos na raiz. Não
há tag envolvida; a versão sai dos manifests.

Optou-se por passos manuais em vez de `tauri-action` porque o `.tar.gz` não sai do bundle do Tauri;
o workflow já tem os artefatos no disco para montá-lo.

### Geração dos artefatos Windows (build manual no Actions)

`.github/workflows/build-windows.yml` segue o mesmo modelo: **manual** (`workflow_dispatch`),
`windows-latest`, sem publicar release. Passos:

1. Node 22, `npm ci` e cache de Cargo para `src-tauri`.
2. **Confere a versão** do `tauri.conf.json` contra o `[workspace.package]` do `Cargo.toml` (mesmo
   critério do workflow Linux; divergência aborta).
3. `npm run tauri -- build --bundles nsis,msi` (perfil release). O override
   `tauri.windows.conf.json` também declara os alvos, então o build local é equivalente.
4. Reúne `.exe` (NSIS) e `.msi` em `artifacts/` e gera `SHA256SUMS`.
5. Sobe o artefato `offshelf-windows-<versão>` (`actions/upload-artifact@v4`, retenção de 30 dias).

Como no Linux, não há tag envolvida: a versão sai dos manifests e o upload do artefato é manual.

### Publicando um release (manual)

1. Commitar e empurrar o código em `main`.
2. **Actions → Build Linux artifacts → Run workflow** (branch `main`); se a release também tiver
   Windows, rodar **Build Windows artifacts** do mesmo commit.
3. Abrir cada run concluído e baixar os artefatos **offshelf-linux-<versão>** e/ou
   **offshelf-windows-<versão>**.
4. **Releases → Draft a new release**, tag `v<versão>` (ex.: `v0.1.0`), alvo `main`.
5. Anexar os arquivos de cada zip (e, se quiser, os `SHA256SUMS`) e publicar.

Como os workflows não escutam `push` de tag, criar a release pela interface **não** dispara outro
build. A tag pode ser criada junto com a release no próprio menu.

Conferir os checksums depois do upload:

```sh
sha256sum -c SHA256SUMS
```

`gh` é opcional; sem ele, tudo é feito pela interface do GitHub.

### Limitações conhecidas do release

- Ubuntu 22.04 (base do runner) exige `libfuse2` para rodar AppImage; o `.deb` não tem essa
  dependência.
- `Flatpak` e `Steam Deck` (Game Mode) **não** têm pacote próprio nesta etapa; o app roda nativo no
  Desktop Mode. Empacotamento Flatpak é trabalho futuro.
- Windows (NSIS/MSI) reusa o mesmo core; o atalho de desktop é um `.url` (não `.lnk`) e não há
  assinatura de código, então o SmartScreen pode avisar na primeira execução.
- `.url`, `IconFile` e a detecção de `steam.exe` foram validados por compilação cruzada e testes sob
  Wine; a confirmação em Windows 10/11 real segue pendente (`[VALIDAR]`).
