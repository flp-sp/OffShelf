# 02 — Especificação técnica

> Convenção deste documento: itens marcados com **[VALIDAR]** são hipóteses que ainda **não**
> foram confirmadas contra um Steam real. Nenhum código de escrita deve ser fechado antes de
> resolver cada um deles na Etapa 0 (ver `03-plano.md`).

## Estrutura do repositório

```
Offshelf/
├── AGENTS.md
├── SPECS/
│   ├── 00-stack.md
│   ├── 01-escopo.md
│   ├── 02-tecnico.md
│   └── 03-plano.md
├── crates/
│   └── offshelf-core/          # biblioteca Rust: sem UI, testável isoladamente
│       ├── src/
│       │   ├── lib.rs
│       │   ├── paths.rs        # descoberta do Steam (nativo, Flatpak, Windows)
│       │   ├── vdf/            # VDF texto (leitura) e VDF binário (leitura + escrita)
│       │   ├── shortcut.rs     # modelo de atalho, appid, idempotência
│       │   ├── library.rs      # operação "adicionar à biblioteca" (backup, escrita atômica)
│       │   ├── steam_api.rs    # storesearch / appdetails
│       │   ├── assets.rs       # download + conversão das artes
│       │   └── desktop.rs      # atalho no desktop (opcional)
│       └── tests/fixtures/     # shortcuts.vdf reais (anonimizados) + VDFs de exemplo
├── src-tauri/                  # casca Tauri + commands
├── src/                        # frontend Svelte 5
└── .github/workflows/          # build, test, release
```

Motivo do `crates/offshelf-core` separado: a lógica crítica (VDF, appid, escrita) precisa ser
testada por `cargo test` sem abrir janela, e reaproveitada pelo Windows na Etapa 7.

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
pub struct SteamInstall { pub root: PathBuf, pub userdata: PathBuf, pub kind: InstallKind }
pub enum InstallKind { Native, Flatpak, Windows }

pub fn detect() -> Result<SteamInstall, Error>;
pub fn active_user(&self) -> Result<PathBuf, Error>; // <userdata>/<steamid>/config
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
1. Parsear `loginusers.vdf`; escolher conta com `AutoLogin == "1"`.
2. Empate ou ausência da chave: maior `timestamp`.
3. Fallback: `<userdata>/<id>` com mtime mais recente.
4. Se nada for encontrado → erro explícito "não foi possível determinar o usuário ativo".

## `shortcuts.vdf`

- Localização: `<steam>/userdata/<steamid>/config/shortcuts.vdf`.
- Formato: **VDF binário** (type-tagged), começando com `\x00`, raiz `"shortcuts"` contendo chaves
  sequenciais `"0"`, `"1"`, … **[VALIDAR: presença de byte de cabeçalho e terminações]**.
- Campos esperados por entrada **[VALIDAR quais o Steam realmente preenche]**:
  `appid`, `AppName`, `Exe`, `StartDir`, `icon`, `ShortcutPath`, `LaunchOptions`, `IsHidden`,
  `AllowDesktopConfig`, `AllowOverlay`, `OpenVR`, `Devkit`, `DevkitGameID`, `LastPlayTime`, `tags`.
- `Exe` e `StartDir` são gravados **entre aspas** no valor (`"/caminho/jogo"`) — **[VALIDAR]**.

### AppID do atalho não-Steam **[VALIDAR]**

Hipótese: `appid = crc32(nome_do_arquivo_exe_em_lowercase + nome_do_jogo_do_atalho)` interpretado
como `i32`. O valor negativo aparece no `shortcuts.vdf`; o nome dos arquivos de arte usa o valor
**não assinado** (`appid + 2^32`). Precisa ser comprovado comparando com um atalho criado à mão no
cliente (Etapa 0) — se divergir, o mapeamento arte↔atalho quebra silenciosamente, então esse é o
teste mais importante do projeto.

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
