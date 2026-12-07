<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    addShortcut,
    detectSteam,
    gameDetails,
    localFileUrl,
    previewAssets,
    searchGames,
  } from "./lib/api";
  import { ASSET_KINDS } from "./lib/types";
  import type {
    AddShortcutResult,
    AssetKind,
    AssetSelection,
    GameDetails,
    IconSource,
    PreviewAsset,
    SearchItem,
    SteamInfo,
  } from "./lib/types";

  type Step = "search" | "preview" | "result";
  type Mode = "store" | "manual";
  type Status = "saved" | "skipped" | "unavailable";

  const emptySelection: AssetSelection = {
    header: true,
    portrait: true,
    hero: true,
    logo: true,
    icon: true,
  };

  const iconSourceLabels: Record<IconSource, string> = {
    steam: "ícone oficial da Steam",
    executable: "ícone do executável",
    preserved: "ícone existente preservado",
    none: "nenhum",
  };

  let steam = $state<SteamInfo | null>(null);
  let booting = $state(true);
  let bootError = $state("");

  let mode = $state<Mode>("store");
  let step = $state<Step>("search");

  // Busca
  let query = $state("");
  let appidText = $state("");
  let searching = $state(false);
  let searchError = $state("");
  let results = $state<SearchItem[]>([]);

  // Jogo selecionado
  let selectedAppid = $state<number | null>(null);
  let details = $state<GameDetails | null>(null);
  let previews = $state<PreviewAsset[]>([]);
  let loadingGame = $state(false);

  // Formulário
  let name = $state("");
  let exe = $state("");
  let startDir = $state("");
  let launchOptions = $state("");
  let selection = $state<AssetSelection>({ ...emptySelection });
  let desktopShortcut = $state(false);

  // Envio
  let submitting = $state(false);
  let submitError = $state("");
  let pendingOverwrite = $state<AddShortcutResult | null>(null);
  let result = $state<AddShortcutResult | null>(null);

  let hasSteam = $derived(steam?.found === true);
  let canSubmit = $derived(
    hasSteam && name.trim().length > 0 && exe.trim().length > 0 && !submitting
  );
  let availablePreviewKinds = $derived(
    new Set(previews.filter((asset) => asset.available).map((asset) => asset.kind))
  );

  onMount(async () => {
    try {
      steam = await detectSteam();
      if (!steam.found) {
        bootError = steam.error ?? "Steam não encontrado.";
      }
    } catch (error) {
      bootError = String(error);
    } finally {
      booting = false;
    }
  });

  function parseAppid(text: string): number | null {
    const trimmed = text.trim();
    if (!/^\d+$/.test(trimmed)) return null;
    const value = Number(trimmed);
    return Number.isSafeInteger(value) && value > 0 ? value : null;
  }

  function dirname(path: string): string {
    const index = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
    return index > 0 ? path.slice(0, index) : path;
  }

  async function doSearch() {
    if (searching) return;
    const term = query.trim();
    const appid = parseAppid(appidText);
    if (!term && appid === null) {
      searchError = "Digite o nome do jogo ou um AppID.";
      return;
    }

    searching = true;
    searchError = "";
    results = [];

    try {
      if (appid !== null) {
        await selectAppid(appid);
      } else {
        results = await searchGames(term);
        if (results.length === 0) {
          searchError = "Nenhum jogo encontrado na loja Steam.";
        }
      }
    } catch (error) {
      searchError = String(error);
    } finally {
      searching = false;
    }
  }

  async function selectAppid(appid: number) {
    loadingGame = true;
    searchError = "";
    submitError = "";
    step = "preview";

    try {
      const [info, assets] = await Promise.all([gameDetails(appid), previewAssets(appid)]);
      details = info;
      previews = assets;
      selectedAppid = appid;
      name = info.name;
      selection = {
        header: assets.find((asset) => asset.kind === "header")?.available ?? false,
        portrait: assets.find((asset) => asset.kind === "portrait")?.available ?? false,
        hero: assets.find((asset) => asset.kind === "hero")?.available ?? false,
        logo: assets.find((asset) => asset.kind === "logo")?.available ?? false,
        icon: assets.find((asset) => asset.kind === "icon")?.available ?? false,
      };
    } catch (error) {
      details = null;
      previews = [];
      step = "search";
      searchError = String(error);
    } finally {
      loadingGame = false;
    }
  }

  function startManual() {
    mode = "manual";
    details = null;
    previews = [];
    selectedAppid = null;
    name = "";
    exe = "";
    startDir = "";
    launchOptions = "";
    selection = { ...emptySelection };
    searchError = "";
    submitError = "";
    step = "preview";
  }

  function backToSearch() {
    step = "search";
    details = null;
    previews = [];
    selectedAppid = null;
    submitError = "";
  }

  async function browseExe() {
    try {
      const picked = await open({
        multiple: false,
        directory: false,
        title: "Escolha o executável do jogo",
      });
      if (typeof picked === "string") {
        exe = picked;
        if (!startDir.trim()) {
          startDir = dirname(picked);
        }
      }
    } catch (error) {
      submitError = String(error);
    }
  }

  async function browseStartDir() {
    try {
      const picked = await open({
        multiple: false,
        directory: true,
        title: "Escolha a pasta de início",
      });
      if (typeof picked === "string") {
        startDir = picked;
      }
    } catch (error) {
      submitError = String(error);
    }
  }

  function selectedKinds(): AssetKind[] {
    return ASSET_KINDS.filter(
      (kind) => selection[kind] && availablePreviewKinds.has(kind)
    );
  }

  async function submit(overwrite = false) {
    if (!canSubmit) return;
    submitting = true;
    submitError = "";

    try {
      const response = await addShortcut({
        storeAppid: mode === "store" ? selectedAppid : null,
        name: name.trim(),
        exe: exe.trim(),
        startDir: startDir.trim() || null,
        launchOptions: launchOptions.trim() || null,
        assets: mode === "store" ? selectedKinds() : [],
        overwriteAssets: overwrite,
        createDesktopShortcut: desktopShortcut,
      });

      if (!overwrite && response.assets.some((asset) => asset.status === "skipped")) {
        pendingOverwrite = response;
        return;
      }

      pendingOverwrite = null;
      result = response;
      step = "result";
    } catch (error) {
      submitError = String(error);
    } finally {
      submitting = false;
    }
  }

  function keepExisting() {
    if (pendingOverwrite) {
      result = pendingOverwrite;
      pendingOverwrite = null;
      step = "result";
    }
  }

  function reset() {
    mode = "store";
    step = "search";
    query = "";
    appidText = "";
    results = [];
    selectedAppid = null;
    details = null;
    previews = [];
    name = "";
    exe = "";
    startDir = "";
    launchOptions = "";
    selection = { ...emptySelection };
    desktopShortcut = false;
    searchError = "";
    submitError = "";
    pendingOverwrite = null;
    result = null;
  }

  function formatBytes(bytes: number | null): string {
    if (bytes === null) return "";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  const statusLabels: Record<Status, string> = {
    saved: "gravada",
    skipped: "mantida",
    unavailable: "indisponível",
  };
</script>

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <span class="mark">◧</span>
      <div>
        <h1>OffShelf</h1>
        <p>Adicione jogos que não estão na Steam à sua biblioteca</p>
      </div>
    </div>

    <div class="status">
      {#if booting}
        <span class="pill pill-dim">detectando Steam…</span>
      {:else if steam?.found}
        <span class="pill pill-ok">Steam: {steam.persona ?? steam.accountName ?? "ativo"}</span>
        {#if steam.steamRunning}
          <span class="pill pill-warn">cliente aberto</span>
        {/if}
      {:else}
        <span class="pill pill-danger">Steam não encontrado</span>
      {/if}
    </div>
  </header>

  {#if bootError}
    <div class="banner banner-danger">
      <strong>Não foi possível usar o OffShelf.</strong>
      <span>{bootError}</span>
      <span class="dim">
        Instale o Steam e abra-o pelo menos uma vez para criar o perfil do usuário.
      </span>
    </div>
  {/if}

  <main class="content">
    {#if step === "search"}
      <section class="panel">
        <div class="panel-head">
          <h2>Encontrar o jogo</h2>
          <p>Busque pelo nome na loja Steam ou informe o AppID diretamente.</p>
        </div>

        <form
          class="search-row"
          onsubmit={(event) => {
            event.preventDefault();
            doSearch();
          }}
        >
          <label class="field grow">
            <span>Nome do jogo</span>
            <input
              type="text"
              placeholder="ex.: Hollow Knight"
              bind:value={query}
              disabled={searching}
            />
          </label>

          <div class="or">ou</div>

          <label class="field appid">
            <span>AppID</span>
            <input
              type="text"
              inputmode="numeric"
              placeholder="367520"
              bind:value={appidText}
              disabled={searching}
            />
          </label>

          <button class="btn btn-accent" type="submit" disabled={searching}>
            {searching ? "Buscando…" : "Buscar"}
          </button>
        </form>

        {#if searchError}
          <p class="inline-error">{searchError}</p>
        {/if}

        <div class="manual-row">
          <span class="dim">O jogo não existe na Steam?</span>
          <button class="btn btn-ghost" type="button" onclick={startManual}>
            Adicionar sem artes
          </button>
        </div>

        {#if results.length > 0}
          <div class="results">
            {#each results as item (item.appid)}
              <button class="result" type="button" onclick={() => selectAppid(item.appid)}>
                <div class="thumb">
                  {#if item.tinyImage}
                    <img src={item.tinyImage} alt="" loading="lazy" />
                  {:else}
                    <span class="thumb-empty">sem imagem</span>
                  {/if}
                </div>
                <div class="result-info">
                  <strong>{item.name}</strong>
                  <span class="dim">AppID {item.appid}</span>
                </div>
                <span class="result-arrow">→</span>
              </button>
            {/each}
          </div>
        {/if}
      </section>
    {:else if step === "preview"}
      <section class="panel">
        <div class="panel-head panel-head-row">
          <div>
            <h2>{mode === "manual" ? "Adicionar jogo sem artes" : "Revisar e adicionar"}</h2>
            <p>
              {mode === "manual"
                ? "O atalho será criado na biblioteca. As artes podem ser adicionadas depois por um AppID."
                : details
                  ? `${details.name} · AppID ${details.appid}`
                  : "Carregando dados do jogo…"}
            </p>
          </div>
          <button class="btn btn-ghost" type="button" onclick={backToSearch}>
            ← Voltar
          </button>
        </div>

        {#if mode === "store" && details}
          <div class="game-summary">
            {#if details.headerImage}
              <img class="game-hero" src={details.headerImage} alt="" />
            {/if}
            <div class="game-text">
              <div class="tags">
                {#each details.genres as genre (genre)}
                  <span class="tag">{genre}</span>
                {/each}
                {#if !details.kind.startsWith("game")}
                  <span class="tag tag-warn">tipo: {details.kind}</span>
                {/if}
              </div>
              {#if details.description}
                <p class="dim clamp">{details.description}</p>
              {/if}
              <p class="dim small">
                {details.developers.join(", ")}
                {#if details.releaseDate}· {details.releaseDate}{/if}
              </p>
            </div>
          </div>

          <h3 class="section-title">Artes</h3>
          <div class="assets-grid">
            {#each ASSET_KINDS as kind (kind)}
              {@const asset = previews.find((entry) => entry.kind === kind)}
              <div class:disabled={!asset?.available} class="asset-card">
                <div class="asset-preview">
                  {#if asset?.available && asset.path}
                    <img src={localFileUrl(asset.path)} alt={asset.label} />
                  {:else}
                    <div class="asset-missing">
                      <span
                        >{asset?.reason ??
                          (loadingGame ? "carregando…" : "indisponível")}</span
                      >
                    </div>
                  {/if}
                </div>
                <label class="asset-check">
                  <input
                    type="checkbox"
                    checked={selection[kind]}
                    disabled={!asset?.available}
                    onchange={(event) => {
                      selection[kind] = (event.currentTarget as HTMLInputElement).checked;
                    }}
                  />
                  <span>{asset?.label ?? kind}</span>
                  {#if asset?.available && asset.width && asset.height}
                    <span class="dim small">{asset.width}×{asset.height}</span>
                  {/if}
                </label>
              </div>
            {/each}
          </div>
        {:else if loadingGame}
          <p class="dim">Buscando dados e artes na Steam…</p>
        {/if}

        <h3 class="section-title">Atalho</h3>
        <div class="form-grid">
          <label class="field">
            <span>Nome exibido na biblioteca</span>
            <input type="text" bind:value={name} placeholder="Nome do jogo" />
          </label>

          <label class="field">
            <span>Executável</span>
            <div class="input-with-button">
              <input type="text" bind:value={exe} placeholder="/caminho/para/jogo.exe" />
              <button class="btn btn-ghost" type="button" onclick={browseExe}>Escolher…</button>
            </div>
          </label>

          <label class="field">
            <span>Pasta de início <span class="dim small">(opcional)</span></span>
            <div class="input-with-button">
              <input type="text" bind:value={startDir} placeholder="pasta do executável" />
              <button class="btn btn-ghost" type="button" onclick={browseStartDir}>Escolher…</button>
            </div>
          </label>

          <label class="field">
            <span>Opções de lançamento <span class="dim small">(opcional)</span></span>
            <input type="text" bind:value={launchOptions} placeholder="ex.: -windowed" />
          </label>
        </div>

        <label class="desktop-option">
          <input type="checkbox" bind:checked={desktopShortcut} />
          <span>Criar atalho no desktop</span>
          <span class="dim small">(abre o jogo pelo Steam)</span>
        </label>

        {#if submitError}
          <div class="banner banner-danger">{submitError}</div>
        {/if}

        {#if pendingOverwrite}
          <div class="confirm">
            <div>
              <strong>Já existem artes com esse nome.</strong>
              <p class="dim">
                {pendingOverwrite.assets.filter((asset) => asset.status === "skipped").length}
                arte(s) serão preservadas. Deseja substituí-las pelas oficiais da Steam?
              </p>
            </div>
            <div class="confirm-actions">
              <button class="btn btn-ghost" type="button" onclick={keepExisting}>
                Manter as atuais
              </button>
              <button class="btn btn-accent" type="button" onclick={() => submit(true)}>
                Substituir
              </button>
            </div>
          </div>
        {:else}
          <div class="actions">
            <button class="btn btn-accent btn-lg" type="button" onclick={() => submit(false)} disabled={!canSubmit}>
              {submitting ? "Adicionando…" : "Adicionar à biblioteca"}
            </button>
            <span class="dim small">
              {mode === "manual"
                ? "Nenhuma arte será baixada."
                : `${selectedKinds().length} de ${availablePreviewKinds.size} arte(s) selecionada(s)`}
            </span>
          </div>
        {/if}
      </section>
    {:else if step === "result" && result}
      <section class="panel">
        <div class="result-hero">
          <span class="result-icon">✓</span>
          <div>
            <h2>Atalho {result.action}</h2>
            <p class="dim">
              {result.storeName ?? "Jogo"} já está na biblioteca do Steam.
            </p>
          </div>
        </div>

        <dl class="facts">
          <div>
            <dt>AppID do atalho</dt>
            <dd>{result.appid} <span class="dim">(u32 {result.appidU32})</span></dd>
          </div>
          {#if result.storeAppid}
            <div>
              <dt>AppID da loja</dt>
              <dd>{result.storeAppid}</dd>
            </div>
          {/if}
          <div>
            <dt>Ícone</dt>
            <dd>
              {iconSourceLabels[result.iconSource]}
              {#if result.iconPath}
                <span class="dim mono small">{result.iconPath}</span>
              {/if}
            </dd>
          </div>
          {#if result.desktopPath}
            <div>
              <dt>Atalho no desktop</dt>
              <dd class="mono">{result.desktopPath}</dd>
            </div>
          {/if}
          <div>
            <dt>Arquivo</dt>
            <dd class="mono">{result.shortcutsPath}</dd>
          </div>
          {#if result.backupPath}
            <div>
              <dt>Backup</dt>
              <dd class="mono">{result.backupPath}</dd>
            </div>
          {/if}
        </dl>

        {#if result.assets.length > 0}
          <h3 class="section-title">Artes</h3>
          <ul class="outcomes">
            {#each result.assets as asset (asset.kind)}
              <li class:ok={asset.status === "saved"} class:warn={asset.status === "skipped"} class:bad={asset.status === "unavailable"}>
                <span class="outcome-label">{asset.label}</span>
                <span class="mono small">{asset.fileName}</span>
                <span class="outcome-status">
                  {statusLabels[asset.status]}
                  {#if asset.bytes}
                    <span class="dim small">({formatBytes(asset.bytes)})</span>
                  {/if}
                </span>
                {#if asset.reason}
                  <span class="dim small outcome-reason">{asset.reason}</span>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}

        {#if result.warnings.length > 0}
          <div class="banner banner-warn">
            {#each result.warnings as warning (warning)}
              <span>{warning}</span>
            {/each}
          </div>
        {/if}

        {#if result.steamRunning}
          <div class="banner banner-warn">
            <strong>Reinicie o Steam</strong>
            <span>O cliente estava aberto. Feche e abra novamente para ver o jogo na biblioteca.</span>
          </div>
        {/if}

        <div class="actions">
          <button class="btn btn-accent" type="button" onclick={reset}>Adicionar outro jogo</button>
        </div>
      </section>
    {/if}
  </main>

  <footer class="footer">
    <span>OffShelf · artes oficiais da CDN da Steam</span>
    {#if steam?.path}
      <span class="mono dim">{steam.path}</span>
    {/if}
  </footer>
</div>

<style>
  .shell {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 18px 28px;
    border-bottom: 1px solid var(--border);
    background: rgba(16, 18, 23, 0.7);
    backdrop-filter: blur(8px);
    position: sticky;
    top: 0;
    z-index: 10;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .mark {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: 12px;
    background: linear-gradient(145deg, var(--accent), var(--accent-strong));
    color: #fff;
    font-size: 22px;
    font-weight: 700;
  }

  .brand h1 {
    margin: 0;
    font-size: 18px;
    letter-spacing: 0.2px;
  }

  .brand p {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-dim);
  }

  .status {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .pill {
    padding: 5px 11px;
    border-radius: 999px;
    font-size: 12.5px;
    border: 1px solid transparent;
  }

  .pill-ok {
    background: rgba(63, 191, 127, 0.12);
    color: #7ee2b0;
    border-color: rgba(63, 191, 127, 0.35);
  }

  .pill-warn {
    background: rgba(240, 180, 41, 0.12);
    color: #f5cd6b;
    border-color: rgba(240, 180, 41, 0.35);
  }

  .pill-danger {
    background: rgba(239, 91, 91, 0.12);
    color: #ff9b9b;
    border-color: rgba(239, 91, 91, 0.35);
  }

  .pill-dim {
    background: rgba(154, 164, 178, 0.1);
    color: var(--text-dim);
    border-color: var(--border);
  }

  .content {
    flex: 1;
    width: min(1080px, 100%);
    margin: 0 auto;
    padding: 28px 24px 40px;
  }

  .panel {
    background: linear-gradient(180deg, rgba(30, 34, 43, 0.85), rgba(23, 26, 33, 0.85));
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 24px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.35);
  }

  .panel-head h2 {
    margin: 0 0 4px;
    font-size: 22px;
  }

  .panel-head p {
    margin: 0 0 18px;
    color: var(--text-dim);
  }

  .panel-head-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }

  .search-row {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    flex-wrap: wrap;
  }

  .or {
    padding-bottom: 10px;
    color: var(--text-dim);
    font-size: 13px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field.grow {
    flex: 1;
    min-width: 220px;
  }

  .field.appid {
    width: 140px;
  }

  .field > span {
    font-size: 12.5px;
    color: var(--text-dim);
  }

  .field input {
    width: 100%;
    padding: 10px 12px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: #12151b;
    color: var(--text);
    outline: none;
    transition: border-color 0.15s ease;
  }

  .field input:focus {
    border-color: var(--accent);
  }

  .input-with-button {
    display: flex;
    gap: 8px;
  }

  .input-with-button input {
    flex: 1;
  }

  .btn {
    border-radius: 9px;
    border: 1px solid var(--border);
    padding: 10px 16px;
    background: #222732;
    color: var(--text);
    transition:
      transform 0.05s ease,
      background 0.15s ease,
      border-color 0.15s ease;
    white-space: nowrap;
  }

  .btn:active:not(:disabled) {
    transform: translateY(1px);
  }

  .btn-accent {
    background: linear-gradient(145deg, var(--accent), var(--accent-strong));
    border-color: transparent;
    color: #fff;
    font-weight: 600;
  }

  .btn-ghost {
    background: transparent;
  }

  .btn-ghost:hover:not(:disabled) {
    border-color: var(--accent);
  }

  .btn-lg {
    padding: 13px 22px;
    font-size: 15.5px;
  }

  .manual-row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 18px;
    padding-top: 16px;
    border-top: 1px dashed var(--border);
  }

  .results {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 12px;
    margin-top: 20px;
  }

  .result {
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
    padding: 10px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: #171a21;
    color: var(--text);
    transition:
      border-color 0.15s ease,
      background 0.15s ease;
  }

  .result:hover {
    border-color: var(--accent);
    background: #1b2029;
  }

  .thumb {
    width: 92px;
    height: 35px;
    border-radius: 6px;
    overflow: hidden;
    background: #0c0e12;
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .thumb-empty {
    font-size: 10px;
    color: var(--text-dim);
  }

  .result-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .result-info strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .result-info .dim {
    font-size: 12px;
  }

  .result-arrow {
    margin-left: auto;
    color: var(--text-dim);
  }

  .inline-error {
    margin: 14px 0 0;
    color: #ff9b9b;
    font-size: 13.5px;
  }

  .game-summary {
    display: flex;
    gap: 18px;
    align-items: flex-start;
    margin-bottom: 8px;
  }

  .game-hero {
    width: 300px;
    max-width: 42%;
    border-radius: 8px;
    display: block;
  }

  .game-text {
    min-width: 0;
  }

  .tags {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-bottom: 8px;
  }

  .tag {
    font-size: 11.5px;
    padding: 3px 9px;
    border-radius: 999px;
    background: rgba(79, 140, 255, 0.12);
    color: #9cc0ff;
    border: 1px solid rgba(79, 140, 255, 0.3);
  }

  .tag-warn {
    background: rgba(240, 180, 41, 0.12);
    color: #f5cd6b;
    border-color: rgba(240, 180, 41, 0.35);
  }

  .clamp {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .section-title {
    margin: 26px 0 12px;
    font-size: 14px;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    color: var(--text-dim);
  }

  .assets-grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }

  @media (max-width: 900px) {
    .assets-grid {
      grid-template-columns: repeat(2, 1fr);
    }
  }

  .asset-card {
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
    background: #12151b;
  }

  .asset-card.disabled {
    opacity: 0.55;
  }

  .asset-preview {
    aspect-ratio: 16 / 10;
    display: grid;
    place-items: center;
    background: #0c0e12;
    overflow: hidden;
  }

  .asset-preview img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .asset-missing {
    padding: 10px;
    text-align: center;
    font-size: 11.5px;
    color: var(--text-dim);
  }

  .asset-check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 11px;
    font-size: 13px;
    cursor: pointer;
  }

  .asset-check input {
    accent-color: var(--accent);
  }

  .asset-check .dim {
    margin-left: auto;
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  @media (max-width: 760px) {
    .form-grid {
      grid-template-columns: 1fr;
    }
  }

  .desktop-option {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 16px;
    font-size: 13.5px;
  }

  .desktop-option input {
    accent-color: var(--accent);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 22px;
  }

  .confirm {
    margin-top: 22px;
    display: flex;
    gap: 16px;
    align-items: center;
    justify-content: space-between;
    padding: 16px;
    border-radius: 10px;
    border: 1px solid rgba(240, 180, 41, 0.4);
    background: rgba(240, 180, 41, 0.08);
  }

  .confirm p {
    margin: 4px 0 0;
  }

  .confirm-actions {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }

  .banner {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border-radius: 9px;
    margin: 16px 0;
    font-size: 13.5px;
  }

  .banner-danger {
    border: 1px solid rgba(239, 91, 91, 0.4);
    background: rgba(239, 91, 91, 0.1);
    color: #ffb3b3;
  }

  .banner-warn {
    border: 1px solid rgba(240, 180, 41, 0.4);
    background: rgba(240, 180, 41, 0.09);
    color: #f5cd6b;
  }

  .result-hero {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .result-hero h2 {
    margin: 0;
    font-size: 24px;
  }

  .result-icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: rgba(63, 191, 127, 0.15);
    color: var(--success);
    font-size: 26px;
    border: 1px solid rgba(63, 191, 127, 0.4);
  }

  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 12px;
    margin: 22px 0 0;
  }

  .facts > div {
    background: #12151b;
    border: 1px solid var(--border);
    border-radius: 9px;
    padding: 10px 12px;
  }

  .facts dt {
    font-size: 11.5px;
    color: var(--text-dim);
    text-transform: uppercase;
    letter-spacing: 0.6px;
  }

  .facts dd {
    margin: 4px 0 0;
    font-size: 14px;
    overflow-wrap: anywhere;
  }

  .outcomes {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .outcomes li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: #12151b;
    flex-wrap: wrap;
  }

  .outcomes li.ok {
    border-color: rgba(63, 191, 127, 0.3);
  }

  .outcomes li.warn {
    border-color: rgba(240, 180, 41, 0.3);
  }

  .outcomes li.bad {
    border-color: rgba(239, 91, 91, 0.3);
  }

  .outcome-label {
    min-width: 92px;
    font-weight: 600;
  }

  .outcome-status {
    margin-left: auto;
  }

  .outcome-reason {
    flex-basis: 100%;
  }

  .footer {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 28px 18px;
    color: var(--text-dim);
    font-size: 12px;
    border-top: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .dim {
    color: var(--text-dim);
  }

  .small {
    font-size: 12px;
  }

  .mono {
    font-family: "JetBrains Mono", "SFMono-Regular", Consolas, monospace;
    font-size: 12.5px;
  }
</style>
