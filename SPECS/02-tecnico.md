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
│   │   │   ├── library.rs      # (Etapa 2) "adicionar à biblioteca", backup, escrita atômica
│   │   │   ├── steam_api.rs    # (Etapa 3) storesearch / appdetails
│   │   │   ├── assets.rs       # (Etapa 3) download + conversão das artes
│   │   │   └── desktop.rs      # (Etapa 5) atalho no desktop opcional
│   │   └── tests/              # testes de integração + fixtures reais anonimizadas
│   └── offshelf-cli/           # binário `offshelf` (inspeção; cresce nas Etapas 2/3)
├── src-tauri/                  # (Etapa 4) casca Tauri + commands
├── src/                        # (Etapa 4) frontend Svelte 5
└── .github/workflows/          # (Etapa 6) build, test, release
```

Motivo do `crates/offshelf-core` separado: a lógica crítica (VDF, appid, escrita) precisa ser
testada por `cargo test` sem abrir janela, e reaproveitada pelo Windows na Etapa 7. O `src-tauri`
entra só na Etapa 4 para não arrastar dependências de UI em todo `cargo test`.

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
| D7 | Os nomes em `config/grid/` são `<appid><sufixo>.<ext>`, com o appid na forma **não assinada**: `<appid>.jpg` (capa larga), `<appid>p.jpg` (portrait), `<appid>_hero.jpg`, `<appid>_logo.jpg`. A extensão segue o arquivo enviado (`.jpg` nos placeholders) | **confirmado** |
| D8 | O Steam **não valida dimensão nem converte** a arte enviada (aceitou 1332×850 em todos os slots) e não gerou variantes `_2x` | **confirmado**; `_2x` e `_icon` não apareceram |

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
| Windows **[VALIDAR na Etapa 7]** | `%ProgramFiles(x86)%\Steam`, chave `HKCU\Software\Valve\Steam\SteamPath` |
| Windows (biblioteca extra) **[VALIDAR]** | `libraryfolders.vdf` |

Critério de validade: diretório existir **e** conter `config/loginusers.vdf`.

Interface Rust:

```rust
pub struct SteamInstall { root: PathBuf, kind: InstallKind }
pub enum InstallKind { Native, Flatpak } // Windows entra na Etapa 7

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

Chave de deduplicação (`library::exe_key`): caminho do `Exe` sem aspas, absoluto, com symlinks
resolvidos quando o arquivo existe, separadores normalizados para `/`, sem `/` final e
case-insensitive no Windows.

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

`library::steam_running()` varre `/proc` em Linux procurando `comm` igual a `steam`,
`steamwebhelper` ou `steam.sh`. Serve **apenas para avisar** que é preciso reiniciar o cliente;
a gravação acontece do mesmo jeito. Em outros sistemas a função devolve `false` até existir
detecção específica (Windows, Etapa 7).

### CLI `add-shortcut`

```
offshelf add-shortcut --name <nome> --exe <caminho> [--start-dir <dir>] \
                      [--launch-options <args>] [--steam <raiz>]
```

Cria ou atualiza o atalho do usuário ativo e imprime ação, appid (com e sem sinal), caminho do
arquivo, backup e os nomes de arte esperados em `config/grid/`. `--steam` aponta para uma raiz
alternativa, usado para testar contra uma cópia sem tocar na instalação real.

## Artes em `config/grid/`

**Confirmado (D7)**, com arte custom aplicada pela UI do Steam:

| Arte | Arquivo local | Origem na CDN |
|---|---|---|
| Capa larga (grid) | `<appid>.jpg` | `header.jpg` (460×215; os placeholders 1332×850 mantêm essa proporção) |
| Portrait / capa da biblioteca (600×900) | `<appid>p.jpg` | `library_600x900.jpg` |
| Hero (fundo) | `<appid>_hero.jpg` | `library_hero.jpg` |
| Logo | `<appid>_logo.jpg` | `logo.png` (RGBA → precisa PNG) |

Regras derivadas da observação:
- `appid` no nome do arquivo é o **não assinado** (`3937701392`), o mesmo número do `appid` int32.
- A extensão segue o arquivo enviado — o Steam não converte formato (D8). O OffShelf usa a
  extensão da origem: `.jpg` para capa/portrait/hero, `.png` para logo (alfa).
- O Steam não valida dimensão e não gera variantes: gravamos o arquivo **como vem da CDN**, sem
  recorte nem reescala (hero em 3840×1240, portrait em 600×900, logo em RGBA). Se algum dia for
  preciso reescalar, é decisão de produto, não requisito do Steam.
- `<appid>p` é o **portrait**; o sufixo vem depois dos dígitos, sem separador. Os outros usam `_`.

Fora do v1:
- Ícone: a UI de arte custom do Steam oferece **quatro** slots (capa larga, portrait, hero, logo) e
  nenhum arquivo `<appid>_icon.<ext>` apareceu em `grid/`. O campo `icon` do `shortcuts.vdf` é um
  caminho livre para um arquivo de ícone do atalho, não um nome derivado do appid — então ícone não
  entra no v1 (nem pelo `grid/`, nem pelo campo `icon`).
- Variantes `_2x`: não são geradas pelo Steam e não foram observadas. O v1 grava só a versão base —
  o Steam escala.

## Steam Store API

Sem chave, sem CORS (chamadas feitas no Rust).

| Uso | Endpoint | Parâmetros |
|---|---|---|
| Busca por nome | `https://store.steampowered.com/api/storesearch/` | `term`, `l=portuguese`, `cc=BR` |
| Detalhes | `https://store.steampowered.com/api/appdetails` | `appids=<id>`, `l=portuguese`, `cc=BR` |

Campos usados de `appdetails`: `type`, `name`, `steam_appid`, `short_description`, `developers`,
`publishers`, `genres`, `release_date`, `header_image`, `capsule_image`.

Regras:
- Filtrar `type == "game"` (ou permitir `dlc`/`demo` com aviso).
- Respeitar um cache local em memória durante a sessão (evitar refetch ao voltar na lista).
- Tratar HTTP 429 com backoff e mensagem clara.
- `cc`/`l` são fixos (`BR`/`portuguese`) no v1; tornar configurável fica para depois.

## Download das artes

Base: `https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/<appid>/<arquivo>`

Confirmado como existente (testado com appid 440): `header.jpg`, `library_600x900.jpg`,
`library_600x900_2x.jpg`, `library_hero.jpg`, `logo.png`, `capsule_616x353.jpg`.
Confirmado como **inexistente**: `library_hero_2x.jpg`.

Regras:
- 404 em uma arte não aborta a operação; registra "indisponível" e segue.
- Grava direto no destino final via `.tmp` + `rename`.
- Nunca sobrescreve arte existente sem confirmar na UI (o usuário pode ter arte custom).

## Atalho no desktop (opcional, desmarcado)

Destino: `steam://rungameid/<appid_nao_assinado>` — preserva overlay e contagem de horas e não
depende do caminho do executável.

| Plataforma | Implementação |
|---|---|
| Linux | arquivo `.desktop` em `$XDG_DESKTOP_DIR` (ou `~/Área de Trabalho`, `~/Desktop`), `chmod +x`, `Type=Application` |
| Windows | `InternetShortcut` (`.url`) ou `.lnk` via crate `windows` **[VALIDAR na Etapa 7]** |

Nunca falhar a operação principal por causa disso: erro no atalho é reportado como aviso separado.

## Detecção de Steam em execução

- Linux: procurar processo `steam` (ex.: `/proc/*/comm`).
- Windows: `steam.exe` na lista de processos.
- Efeito: apenas um aviso na UI ("reinicie o Steam para ver o jogo"). **Não** bloqueia a gravação.

## Modelo de erros do core

```rust
pub enum Error {
    SteamNotFound,
    ActiveUserNotFound,
    ShortcutsRead(PathBuf, io::Error),
    ShortcutsParse(String),
    ShortcutsWrite(PathBuf, io::Error),
    ValidationFailed { restored: bool },
    Api(String),
    AssetUnavailable { kind: AssetKind, url: String },
    PermissionDenied(PathBuf),
    FeaturesDisabled,
}
```

Cada erro precisa de mensagem acionável em português; nada de "erro desconhecido".

## Superfície Tauri (`#[tauri::command]`)

| Comando | Entrada | Saída |
|---|---|---|
| `detect_steam` | — | caminho, tipo de instalação, persona do usuário ativo, Steam rodando? |
| `search_games` | `query` | lista `{ appid, name, tiny_image }` |
| `game_details` | `appid` | metadados + URLs das artes disponíveis |
| `preview_assets` | `appid` | caminhos locais em cache + dimensões |
| `add_shortcut` | `{ appid?, name, exe, start_dir, launch_options, assets, create_desktop_shortcut }` | `{ appid_calculado, artes_gravadas, avisos }` |

O frontend **não** acessa disco, rede ou variáveis de ambiente. Tudo passa por esses comandos.
