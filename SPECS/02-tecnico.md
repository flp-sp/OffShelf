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
│   │   │   ├── shortcut.rs     # (Etapa 1) modelo de atalho e idempotência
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
| D4 | `Exe` é gravado **com aspas literais dentro da string** (`"\"/caminho/jogo.exe\""`), enquanto `StartDir` **não** tem aspas | **observado** (ver D5); implementação precisa tolerar os dois casos |
| D5 | A entrada existente foi criada por um instalador de terceiro (`LaunchOptions` com `WINEDLLOVERRIDES=...OnlineFix64...`), então o `appid` dela (`-1196506412` / u32 `3098460884`) **não** bate com nenhum candidato de `crc32` | fórmula do appid **continua [VALIDAR]** |
| D6 | `config/grid/` estava vazia: nomes e dimensões das artes **continuam [VALIDAR]** | pendente de atalho criado pelo próprio Steam |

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

### AppID do atalho não-Steam **[VALIDAR]**

Hipótese: `appid = crc32(exe_em_minusculas + nome)` interpretado como `i32`, com o bit mais alto
ligado (por isso o valor negativo). O nome dos arquivos de arte usaria o valor **não assinado**.

Estado: **não comprovado**. A única entrada real disponível foi criada por instalador de terceiro
(D5) e o `appid` dela não bate com nenhum dos 5 candidatos testados — o que sugere que ela nem foi
derivada por `crc32`. `offshelf dump` já imprime os candidatos e marca qual bate (ou avisa que
nenhum bateu), então basta rodar de novo depois de criar um atalho **pelo próprio Steam**.

Consequência de errar isso: a arte não aparece na biblioteca, silenciosamente. É o teste mais
importante do projeto.

### Escrita segura (obrigatória)

1. Ler arquivo atual (0 bytes/vazio é válido).
2. Copiar para `shortcuts.vdf.bak-YYYYMMDD-HHMMSS` ao lado do original.
3. Serializar VDF binário com a entrada nova/atualizada.
4. Gravar em `shortcuts.vdf.tmp` no **mesmo diretório** e `rename()` sobre o original (atômico no
   mesmo filesystem).
5. Reabrir o arquivo gravado e validar que parseia e contém a entrada esperada; se falhar, restaurar
   o backup e retornar erro.

### Idempotência

Chave de deduplicação: caminho normalizado do `Exe` (absoluto, sem symlinks, case-insensitive no
Windows). Atalho já existente com o mesmo `Exe` → atualizar `AppName`, `LaunchOptions` e `icon`
na entrada existente, mantendo `appid` (portanto mantendo as artes já baixadas).

## Artes em `config/grid/` **[VALIDAR nomes e dimensões]**

Hipótese de mapeamento entre arte da Steam e arquivo local:

| Arte | Arquivo local (hipótese) | Dimensão alvo | Origem na CDN |
|---|---|---|---|
| Portrait / capa da biblioteca | `<appid>p.png` | 600×900 | `library_600x900.jpg` |
| Portrait @2x | `<appid>p_2x.png` (?) | 1200×1800 | `library_600x900_2x.jpg` |
| Hero (fundo) | `<appid>_hero.png` | 1920×620 | `library_hero.jpg` (3840×1240) |
| Logo | `<appid>_logo.png` | conforme original | `logo.png` (RGBA) |
| Header | `<appid>_header.png` (?) | 460×215 | `header.jpg` |
| Ícone | `<appid>_icon.png` (?) | 256×256 | derivado |

Decisão pendente na Etapa 0: **recortar** hero para 1920×620 ou usar os 3840×1240 como estão.
Converter sempre para PNG com fundo preservado para hero/logo (o logo precisa de alfa).

Nada desta tabela está confirmado: em 2026-12-07 a pasta `grid/` da instalação de referência estava
vazia (D6). O `offshelf dump` já lista os arquivos com dimensão, sufixo e o atalho correspondente,
então a validação é só rodar de novo depois de aplicar arte custom em um atalho criado pelo Steam.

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
