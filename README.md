# OffShelf

Adicione jogos que não estão na Steam à sua biblioteca do Steam — com capa, hero, logo e ícone
aplicados automaticamente, a partir do nome do jogo ou do AppID da Steam.

> Status: **especificação concluída, implementação não iniciada** (Etapa 0 do plano).
> Este README é um overview vivo e será atualizado a cada etapa.

## Sobre

Quem compra um jogo na GOG, na Epic, em mídia física ou em emulador sabe o trabalho que é deixá-lo
apresentável no Steam: criar o atalho na mão, caçar arte em site de terceiros, renomear arquivo com
um ID esquisito e torcer para o cliente aceitar.

O OffShelf faz isso em um fluxo só: você busca o jogo pelo nome ou informa o AppID, vê as artes
oficiais antes de aplicar e o app grava o atalho e as imagens direto na sua instalação do Steam —
com backup automático antes de tocar em qualquer arquivo.

## Como funciona

1. **Busca** — o app consulta a Steam Store API por nome (ou usa o AppID informado).
2. **Preview** — capa (portrait), hero, logo, header e ícone são baixados da CDN da Steam e
   mostrados antes de qualquer gravação.
3. **Gravação** — a entrada é inserida no `shortcuts.vdf` do usuário Steam ativo e as artes vão para
   `config/grid/`, com escrita atômica e verificação depois de gravar.
4. **Resultado** — o jogo aparece na biblioteca do Steam; se o cliente estava aberto, o app avisa
   que é preciso reiniciar.

## Funcionalidades planejadas (v1)

- [ ] Busca por nome e por AppID
- [ ] Preview e seleção das artes antes de aplicar
- [ ] Entrada na biblioteca do Steam com capa, hero, logo, header e ícone
- [ ] Backup, escrita atômica e restauração automática em caso de falha
- [ ] Atualiza a entrada existente em vez de duplicar (dedupe pelo executável)
- [ ] Fluxo para jogo sem correspondência na Steam (atalho sem artes)
- [ ] Atalho opcional na Área de Trabalho (desmarcado por padrão)
- [ ] Suporte a Linux nativo, Flatpak/Steam Deck e Windows

## Stack

| Camada | Tecnologia |
|---|---|
| App desktop | [Tauri v2](https://tauri.app) |
| Core | Rust (`reqwest`, `image`, VDF binário próprio) |
| Interface | Svelte 5 + Vite + TypeScript |
| Dados e artes | Steam Store API + CDN `shared.akamai.steamstatic.com` |

Tudo roda localmente: sem servidor, sem conta, sem chave de API.

## Roadmap

| Etapa | Entrega |
|---|---|
| 0 | Bootstrap do repositório + validação do formato real dos arquivos do Steam |
| 1 | Descoberta do Steam e leitura do `shortcuts.vdf` |
| 2 | Escrita segura do `shortcuts.vdf` |
| 3 | Download e gravação das artes |
| 4 | Interface (busca, preview, adicionar) |
| 5 | Atalho opcional no desktop |
| 6 | Release Linux (AppImage, `.deb`, `.tar.gz`) |
| 7 | Suporte a Windows |

Detalhes, critérios de aceite e itens ainda a validar estão em [`SPECS/`](SPECS/).

## Desenvolvimento

O projeto é guiado por especificação. Antes de escrever código, leia:

- [`SPECS/00-stack.md`](SPECS/00-stack.md) — decisão de stack e justificativas
- [`SPECS/01-escopo.md`](SPECS/01-escopo.md) — escopo do v1, fluxos e não-objetivos
- [`SPECS/02-tecnico.md`](SPECS/02-tecnico.md) — detalhes técnicos (itens `[VALIDAR]` são hipóteses)
- [`SPECS/03-plano.md`](SPECS/03-plano.md) — etapas e critérios de aceite

Enquanto a interface não existe, a inspeção é feita por CLI (somente leitura):

```sh
cargo run -p offshelf-cli -- dump              # instalação, usuário ativo, atalhos e grid
cargo run -p offshelf-cli -- dump --all-fields # com todos os campos e tipos de cada atalho
cargo test && cargo clippy --all-targets -- -D warnings
```

## Limitações conhecidas

- Só há arte automática para jogos presentes no catálogo da Steam. Jogos fora da loja recebem o
  atalho, mas sem imagens.
- macOS não é suportado.
- No Steam Deck, use em **Desktop Mode**; em Game Mode o app funciona como atalho não-Steam, sem
  garantia de boa experiência.
- Os binários de Windows não são assinados, então o SmartScreen vai exibir um aviso na primeira
  execução.

## Aviso

Projeto não oficial, sem qualquer vínculo com a Valve. Steam é marca registrada da Valve Corporation.
O app apenas manipula arquivos locais da sua própria instalação, sempre com backup prévio.

## Licença

Distribuído sob a **GNU General Public License v2.0** — veja [`LICENSE`](LICENSE).
