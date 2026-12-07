# 01 — Escopo

## Problema

Adicionar um jogo não-Steam ao Steam hoje é manual: criar o atalho no cliente, depois buscar capa,
hero, logo e ícone em sites de terceiros e salvar cada arquivo com o nome correto em `config/grid/`.
É lento, repetitivo e fácil de errar (o nome do arquivo depende de um appid calculado).

## Objetivo

Dado um jogo que existe na Steam (mesmo que a cópia instalada não seja da Steam), criar a entrada
na **biblioteca do launcher** com as artes oficiais da CDN da Steam, no menor número de passos.

## Escopo do v1

### Capacidades

1. Buscar jogo por **nome** (`storesearch`) e listar resultados com miniatura.
2. Identificar jogo por **AppID** digitado diretamente.
3. Mostrar **preview** das artes antes de gravar e permitir escolher quais aplicar.
4. Gravar a entrada no `shortcuts.vdf` → o jogo aparece na biblioteca.
5. Baixar e gravar as artes em `config/grid/` e o ícone no campo `icon` do atalho (com fallback
   para o ícone do executável).
6. Criar atalho no desktop do SO **opcionalmente** (checkbox, desmarcado por padrão).
7. Permitir atalho para jogo **sem correspondência na Steam** (sem artes).

### Comportamentos definidos

| Situação | Comportamento |
|---|---|
| Múltiplos usuários Steam na máquina | Seleção automática do **usuário ativo**; sem UI de seleção |
| Steam em execução | Grava normalmente e informa que é preciso **reiniciar o Steam** para ver o jogo |
| Atalho com o mesmo executável já existente | Atualiza a entrada existente em vez de duplicar |
| Falha no meio da gravação | `shortcuts.vdf` original preservado (backup + escrita atômica) |
| Artes ou ícone indisponíveis na CDN | Grava o atalho sem aquela arte/ícone, sem falhar a operação |
| Jogo fora do catálogo Steam | Cria o atalho sem artes |

### Fluxo principal (UI)

```
[ Buscar: "hollow knight" ]            [ ou AppID: 367520 ]
        │
        ▼
[ Lista de resultados com miniatura ]  →  seleciona um
        │
        ▼
[ Preview: capa larga | capa | hero | logo | ícone ]  →  checkboxes de arte
        │
        ▼
[ Nome exibido | Executável | Opções de lançamento ]  →  [ Adicionar à biblioteca ]
        □ Criar atalho no desktop
        │
        ▼
[ Resultado: sucesso + aviso "reinicie o Steam" se estava aberto ]
```

### Não-objetivos do v1

- macOS.
- SteamGridDB, IGDB ou qualquer fonte de arte além da CDN da Steam.
- Editar ou remover atalhos já existentes (a definir se entra no v2).
- Upload de arte custom pelo usuário.
- Sincronização entre máquinas / nuvem.
- Internacionalização da interface.
- Demo no GitHub Pages.

## Pré-requisitos de aceitação

O v1 está pronto quando, em um Linux com Steam instalado, for possível:

1. buscar um jogo por nome e adicioná-lo à biblioteca com as 4 artes em menos de 1 minuto;
2. ver o jogo na biblioteca do Steam com capa larga, capa, hero e logo corretos após reiniciar o
   cliente, além do ícone quando o cliente o renderizar;
3. repetir a operação para o mesmo executável sem gerar entrada duplicada;
4. derrubar o processo durante a gravação e continuar com o `shortcuts.vdf` íntegro.
