# 00 — Stack

Status: **decidido**.

## Decisão

| Camada | Escolha |
|---|---|
| Shell desktop | **Tauri v2** |
| Core | **Rust** |
| Frontend | **Svelte 5 + Vite + TypeScript** |
| HTTP | `ureq` (dentro do Rust, com rustls) |
| Imagens | crate `image` |
| VDF binário | implementação própria (+ `crc32fast`) |
| Fonte de dados | Steam Store API + CDN `shared.akamai.steamstatic.com` |
| Empacotamento | AppImage, `.deb`, `.tar.gz` (Linux) / NSIS + MSI (Windows) |
| CI | GitHub Actions: CI em push/PR (Linux e Windows) + workflows manuais que geram os artefatos para download |
| Alvos | Linux nativo, Flatpak/Steam Deck, Windows. **macOS fora do escopo.** |
| Distribuição | Open source, releases no GitHub |

## Por que desktop e não página estática

O objetivo central é **gravar** uma entrada no `shortcuts.vdf` do usuário e **gravar** artes em
`config/grid/`. Uma página no GitHub Pages não tem acesso ao sistema de arquivos local, então o
requisito principal é impossível de cumprir.

Além disso, a parte de leitura também não fecha no browser. Verificado em 2026-12-07:

| Endpoint | `Access-Control-Allow-Origin` | Utilizável no browser? |
|---|---|---|
| `store.steampowered.com/api/appdetails` | ausente | não |
| `store.steampowered.com/api/storesearch` | ausente | não |
| `steamcommunity.com/actions/SearchApps` | ausente | não |
| SteamGridDB API | ausente (e exige API key) | não |
| `shared.akamai.steamstatic.com` (imagens) | `*` | sim |

Ou seja: até uma página puramente estática precisaria de um proxy CORS só para ler os dados, e
ainda assim não gravaria nada. O GitHub Pages fica reservado a landing page / README; **não** é o app.

## Alternativas descartadas

| Alternativa | Motivo da rejeição |
|---|---|
| Página estática + File System Access API | Só Chromium, usuário escolhe pastas manualmente, obrigaria reimplementar VDF binário em TS e ainda precisaria de proxy CORS |
| Binário local servindo frontend em `localhost` | Mesmo esforço de distribuição do Tauri, UX pior (abre navegador) e pior em Steam Deck |
| Electron | ~150 MB e memória alta para o que o Tauri faz com ~10 MB |
| CLI/TUI | Não permite preview e escolha visual das artes, que é parte do valor |
| Extensão de navegador | Sem acesso a disco sem native messaging host — dobra o trabalho |

## Fatos do ambiente (verificados, não assumidos)

- Steam nativo instalado em `~/.local/share/Steam`, userdata `1329298900`.
- `config/shortcuts.vdf` existente (480 B); `config/grid/` existente e vazia.
- `config/loginusers.vdf` contém `AutoLogin` e `timestamp` por conta.
- `cargo 1.99.1`, `node v22.23.1`, `webkit2gtk-4.1` 2.54.3 presentes → Tauri roda sem instalação extra.
- macOS descartado pelo usuário → CI não precisa de runner macOS.
- Windows: alvo `x86_64-pc-windows-gnu` instalado e `wine` disponível nesta máquina, usados para
  compilar e rodar a suíte do core; o build real (NSIS/MSI) roda no `windows-latest` do Actions.

## Consequências aceitas

- **Sem chave de API**: só Steam Store API. Jogos fora do catálogo Steam não têm arte automática
  (o atalho é criado mesmo assim — ver `01-escopo.md`).
- **Sem assinatura de código no Windows**: o SmartScreen vai avisar. Documentado no README.
- **Ubuntu 22.04 no CI**: é a base do runner e a mesma dos pacotes Linux; o webkit2gtk-4.1 vem de
  `libwebkit2gtk-4.1-dev`.
- **Steam Deck**: suporte oficial em Desktop Mode; em Game Mode o app roda via atalho não-Steam,
  sem garantia de boa experiência.
