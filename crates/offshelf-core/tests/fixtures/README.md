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

## Arquivos esperados

| Arquivo | Para que serve |
|---|---|
| `shortcuts-*.vdf` | validar parser binário e a fórmula do `appid` |
| `loginusers-*.vdf` | validar seleção de usuário ativo |
| `grid-*.json` | nomes e dimensões observados em `config/grid/` (a spec 02 é a fonte da verdade) |

Imagens pequenas usadas para testar dimensão/comportamento de nomes podem ficar aqui, desde que
sejam triviais (por exemplo, 1×1 px) e não arte de jogo.
