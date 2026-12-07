# Fixtures

Arquivos reais do Steam usados pelos testes de integração.

## Origem

O `shortcuts.vdf` daqui tem de vir de um atalho **criado pelo próprio cliente Steam** (Adicionar um
jogo > Jogos não-Steam), com artes custom aplicadas. Entradas injetadas por instaladores de terceiro
não servem como referência: já foi observado um caso em que o `appid` da entrada não correspondia a
nenhum cálculo de `crc32`, provavelmente porque o instalador escreveu o arquivo direto.

## Anonimização obrigatória antes de comitar

- Trocar caminhos absolutos por algo fictício (`/home/user/Jogos/...`).
- Trocar SteamID64 por um valor inventado, mantendo válida a conversão para SteamID32
  (`account_id = steam_id64 − 76561197960265728`).
- Remover nomes de conta e persona.
- Manter **byte a byte** o resto: tipos, ordem dos campos, aspas em `Exe`, conteúdo de `tags`.
  Preservar o formato é o motivo da fixture existir.

## Arquivos

| Arquivo | Origem | Para que serve |
|---|---|---|
| `shortcuts-2026-12-07.vdf` | `shortcuts.vdf` real (873 B) com 2 atalhos: um criado por instalador de terceiro e um criado pela UI do Steam, ambos com caminhos trocados | validar parser binário, tipos dos campos, aspas em `Exe` e leitura do `appid` |
| `loginusers-2026-12-07.vdf` | `config/loginusers.vdf` real, com SteamID64 e nomes trocados por valores fictícios | validar parser de VDF texto e a conversão SteamID64 → SteamID32 |
| `grid-2026-12-07.json` | nomes e dimensões observados em `config/grid/` após arte custom aplicada pela UI do Steam; a mesma imagem 1332×850 foi usada nos quatro slots, por isso o logo ficou `.jpg` | fixar o mapeamento `<appid><sufixo>.<ext>` e a regra "a extensão segue a origem" (a spec 02 é a fonte da verdade) |

Imagens pequenas usadas para testar dimensão/comportamento de nomes podem ficar aqui, desde que
sejam triviais (por exemplo, 1×1 px) e não arte de jogo.
