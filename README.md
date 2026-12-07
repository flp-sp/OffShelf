# OffShelf

Adicione jogos que não estão na Steam à sua biblioteca do Steam — com capa larga, capa (portrait),
hero, logo e ícone aplicados automaticamente, a partir do nome do jogo ou do AppID da Steam.

> Status: **Linux jogável de ponta a ponta**; **Windows implementado** (NSIS/MSI), com validação em
> Windows 10/11 real ainda pendente. Etapas 0–6 concluídas e Etapa 7 implementada
> (`SPECS/03-plano.md`): leitura e escrita do `shortcuts.vdf`, artes, ícone, interface, atalho
> opcional no desktop (`.desktop`/`.url`) e empacotamento Linux/Windows.

## Sobre

Quem compra um jogo na GOG, na Epic, em mídia física ou em emulador sabe o trabalho que é deixá-lo
apresentável no Steam: criar o atalho na mão, caçar arte em site de terceiros, renomear arquivo com
um ID esquisito e torcer para o cliente aceitar.

O OffShelf faz isso em um fluxo só: você busca o jogo pelo nome ou informa o AppID, vê as artes
oficiais antes de aplicar e o app grava o atalho e as imagens direto na sua instalação do Steam —
com backup automático antes de tocar em qualquer arquivo.

## Como funciona

1. **Busca** — o app consulta a Steam Store API por nome (ou usa o AppID informado).
2. **Preview** — capa larga, capa (portrait), hero, logo e ícone são baixados da CDN da Steam e
   mostrados antes de qualquer gravação.
3. **Gravação** — a entrada é inserida no `shortcuts.vdf` do usuário Steam ativo (backup, escrita
   atômica e verificação depois de gravar) e as artes vão para `config/grid/`. O ícone entra no
   campo `icon` do atalho, com fallback para o ícone do executável.
4. **Resultado** — o jogo aparece na biblioteca do Steam; se o cliente estava aberto, o app avisa
   que é preciso reiniciar. Opcionalmente, cria um atalho na Área de Trabalho que abre o jogo
   **pelo** Steam (`steam://rungameid/<appid>`), preservando overlay e horas.

Nada é recortado nem reescalado: as artes são gravadas como vêm da CDN.

## Funcionalidades

- [x] Busca por nome e por AppID
- [x] Preview e seleção das artes (e do ícone) antes de aplicar
- [x] Entrada na biblioteca do Steam com capa larga, capa, hero e logo
- [x] Backup, escrita atômica e restauração automática em caso de falha
- [x] Atualiza a entrada existente em vez de duplicar (dedupe pelo executável)
- [x] Fluxo para jogo sem correspondência na Steam (atalho sem artes)
- [x] Atalho opcional na Área de Trabalho (desmarcado por padrão)
- [x] Linux nativo (AppImage, `.deb`, `.tar.gz`)
- [x] Windows nativo (NSIS/MSI) — validação em Windows 10/11 real pendente
- [ ] Flatpak/Steam Deck empacotado — hoje roda nativo no Desktop Mode

## Instalação

Baixe o artefato mais recente em [Releases](https://github.com/flp-sp/OffShelf/releases):

| Artefato | Como usar |
|---|---|
| `OffShelf_<versão>_amd64.deb` | `sudo apt install ./OffShelf_<versão>_amd64.deb` |
| `OffShelf_<versão>_amd64.AppImage` | `chmod +x` e executar (Ubuntu 22.04 precisa de `libfuse2`) |
| `offshelf-<tag>-linux-x86_64.tar.gz` | binário solto: extraia e rode `./offshelf` |
| `OffShelf_<versão>_x64-setup.exe` (Windows) | execute o instalador NSIS; se o SmartScreen avisar, use **Mais informações → Executar assim mesmo** |
| `OffShelf_<versão>_x64_en-US.msi` (Windows) | instalador MSI para ambientes gerenciados |

Requisitos de runtime no Linux (já resolvidos pelo `.deb`): `libwebkit2gtk-4.1-0` e
`libgtk-3-0`. No Windows, o WebView2 é baixado pelo instalador quando ausente.
Os binários **não são assinados** em nenhuma plataforma: no Windows isso faz o SmartScreen avisar
na primeira execução.

## Uso

1. Abra o OffShelf. O app detecta a instalação do Steam e o usuário ativo automaticamente.
2. Busque pelo nome do jogo ou digite o AppID da Steam e escolha o resultado.
3. Confira o preview; desmarque o que não quiser aplicar.
4. Preencha o executável (o campo de pasta de início é preenchido sozinho) e clique em adicionar.
5. Reinicie o Steam se ele estava aberto. O jogo aparece na biblioteca com as artes.

Se alguma arte já existir, o app **não sobrescreve** sem confirmação. Se o jogo não estiver no
catálogo da Steam, o atalho é criado mesmo assim, sem artes.

## Stack

| Camada | Tecnologia |
|---|---|
| App desktop | [Tauri v2](https://tauri.app) |
| Core | Rust (VDF binário próprio, `ureq` + rustls, `image`) |
| Interface | Svelte 5 + Vite + TypeScript |
| Dados e artes | Steam Store API (`storesearch`, `appdetails`), `IStoreBrowseService/GetItems` e CDN da Steam |

Tudo roda localmente: sem servidor, sem conta, sem chave de API.

## Desenvolvimento

O projeto é guiado por especificação. Antes de escrever código, leia:

- [`SPECS/00-stack.md`](SPECS/00-stack.md) — decisão de stack e justificativas
- [`SPECS/01-escopo.md`](SPECS/01-escopo.md) — escopo do v1, fluxos e não-objetivos
- [`SPECS/02-tecnico.md`](SPECS/02-tecnico.md) — detalhes técnicos (itens `[VALIDAR]` são hipóteses)
- [`SPECS/03-plano.md`](SPECS/03-plano.md) — etapas e critérios de aceite

```sh
npm install
npm run tauri dev                       # app em modo desenvolvimento

cargo test                              # core + CLI (98 testes)
cargo clippy --all-targets -- -D warnings
cargo fmt --check

cd src-tauri && cargo clippy --all-targets -- -D warnings   # casca Tauri
npm run check && npm run build          # svelte-check + build do frontend

# Alvo Windows (compilação cruzada; os testes rodam sob Wine quando disponível)
cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu --all-targets
```

O `src-tauri` tem workspace próprio; por isso os comandos Rust da casca rodam de dentro dele.
A CI (`.github/workflows/ci.yml`) repete esses passos em push/PR, incluindo um job `core-windows`.

Inspeção somente leitura da instalação real:

```sh
cargo run -p offshelf-cli -- dump              # instalação, usuário ativo, atalhos e grid
cargo run -p offshelf-cli -- dump --all-fields # com todos os campos e tipos de cada atalho
```

## Release

Os artefatos Linux (AppImage, `.deb` e `.tar.gz`) são gerados pelo workflow manual
**Actions → Build Linux artifacts → Run workflow**; os do Windows (NSIS e MSI) pelo
**Actions → Build Windows artifacts → Run workflow**. Os dois conferem a versão de
`src-tauri/tauri.conf.json` com a do `Cargo.toml` e sobem os arquivos como artefato do Actions.
Baixe o zip de cada run e anexe os arquivos em **Releases → Draft a new release** com a tag
`v<versão>` (ex.: `v0.1.0`). Os workflows não publicam sozinhos, então criar a release pela
interface não dispara outro build.

## Limitações conhecidas

- Só há arte automática para jogos presentes no catálogo da Steam. Jogos fora da loja recebem o
  atalho, mas sem imagens.
- **Logo nem sempre existe**: muitos jogos novos não têm `library_logo` na API nem `logo.png` na
  CDN. Nesse caso só o logo fica de fora; o resto é gravado normalmente.
- O ícone usa o `community_icon` (JPEG 32×32) da Steam; se o cliente não o renderizar, o campo
  `icon` já cai para o ícone do executável quando não há ícone da Steam.
- No GNOME, o atalho da Área de Trabalho pode pedir "Allow Launching" na primeira vez.
- No Windows, o atalho opcional da Área de Trabalho é um `.url` e usa o ícone do executável
  (o JPEG 32×32 da Steam não serve em `IconFile`).
- macOS não é suportado.
- No Steam Deck, use em **Desktop Mode**; em Game Mode o app funciona como atalho não-Steam, sem
  garantia de boa experiência.
- Os binários de Windows não são assinados, então o SmartScreen exibe um aviso na primeira
  execução; o fluxo `.url`/detecção em Windows 10/11 real ainda precisa ser confirmado.

## Aviso

Projeto não oficial, sem qualquer vínculo com a Valve. Steam é marca registrada da Valve Corporation.
O app apenas manipula arquivos locais da sua própria instalação, sempre com backup prévio.

## Licença

Distribuído sob a **GNU General Public License v2.0** — veja [`LICENSE`](LICENSE).
