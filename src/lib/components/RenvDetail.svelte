<script lang="ts">
  // An R project managed by renv, shown read-only: what renv.lock records,
  // what the project library holds, and the R code to activate, manage or
  // remove renv. The app never changes the project itself.
  import { Check, Copy, FolderOpen, Search, TriangleAlert, X } from "@lucide/svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { api, errorText, type PythonEnv, type RenvInfo, type RenvPackage } from "../api";
  import { KIND_SINGULAR, plural, relativeTime, shortDate, shortPath } from "../format";
  import { app } from "../state.svelte";

  let { env }: { env: PythonEnv } = $props();

  let info = $state<RenvInfo | null>(null);
  let error = $state<string | null>(null);
  let filter = $state("");
  let copied = $state<string | null>(null);

  $effect(() => {
    api.renvInfo(env.root).then((i) => (info = i)).catch((e) => (error = errorText(e)));
  });

  const home = $derived(app.defaults?.home);
  // R wants forward slashes in paths, also on Windows
  const project = $derived(env.root.replaceAll("\\", "/"));

  type Status = "ok" | "withR" | "differs" | "missing" | "unrecorded";
  function status(p: RenvPackage): Status {
    if (p.locked && p.installed) return p.locked === p.installed ? "ok" : "differs";
    // base and recommended packages (Matrix, MASS…) live in R's own library
    if (p.locked && (p.priority === "base" || p.priority === "recommended")) return "withR";
    return p.locked ? "missing" : "unrecorded";
  }
  const STATUS_TEXT: Record<Status, string> = {
    ok: "",
    withR: "installed with R itself, not in the project library",
    differs: "differs from renv.lock",
    missing: "not installed",
    unrecorded: "not in renv.lock",
  };

  const rows = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    const list = info?.packages ?? [];
    return q ? list.filter((p) => `${p.name} ${p.source ?? ""}`.toLowerCase().includes(q)) : list;
  });
  const outOfStep = $derived((info?.packages ?? []).filter((p) => !["ok", "withR"].includes(status(p))).length);

  const facts = $derived.by(() => {
    const out: { label: string; value: string; title?: string }[] = [];
    out.push({ label: "R version", value: info?.rVersion ?? env.version ?? "not recorded" });
    if (info?.bioconductor) out.push({ label: "Bioconductor", value: info.bioconductor });
    if (info) {
      const recorded = info.packages.filter((p) => p.locked).length;
      const installed = info.packages.filter((p) => p.installed).length;
      out.push({ label: "Packages", value: `${recorded} recorded · ${installed} in project library` });
      out.push({ label: "Auto-load", value: info.autoload ? "On (.Rprofile)" : "Off" });
      if (info.lockModified)
        out.push({ label: "renv.lock saved", value: shortDate(info.lockModified), title: relativeTime(info.lockModified) });
    }
    return out;
  });

  const tab = $derived(app.tab === "activate" || app.tab === "manage" ? app.tab : "packages");
  const tabs = $derived([
    { id: "packages" as const, label: "Packages", count: info?.packages.length },
    { id: "activate" as const, label: "Activate" },
    { id: "manage" as const, label: "Manage in R" },
  ]);

  type Snippet = { label: string; code: string };
  const activate = $derived<Snippet[]>([
    { label: "From any R session", code: `renv::load("${project}")` },
    { label: "Check it is active", code: ".libPaths()[1]" },
    { label: "Turn auto-load back on", code: `renv::activate("${project}")` },
  ]);
  const manage = $derived<{ title: string; items: Snippet[] }[]>([
    {
      title: "Check and record",
      items: [
        { label: "Compare library and renv.lock", code: "renv::status()" },
        { label: "Record installed packages", code: "renv::snapshot()" },
        { label: "Install what renv.lock lists", code: "renv::restore()" },
      ],
    },
    {
      title: "Add, update and remove packages",
      items: [
        { label: "From CRAN", code: 'renv::install("Seurat")' },
        { label: "From Bioconductor", code: 'renv::install("bioc::SingleCellExperiment")' },
        { label: "From GitHub", code: 'renv::install("merlab/MANDALA")' },
        { label: "A specific version", code: 'renv::install("Seurat@4.4.0")' },
        { label: "Update all packages", code: "renv::update()" },
        { label: "Uninstall one package", code: 'renv::remove("Seurat")' },
        { label: "Drop packages no longer used", code: "renv::clean()" },
      ],
    },
  ]);
  const removeAll = $derived(`renv::deactivate(project = "${project}", clean = TRUE)`);
  const stopOnly = $derived(`renv::deactivate(project = "${project}")`);

  async function copy(code: string) {
    try {
      await writeText(code);
      copied = code;
      setTimeout(() => copied === code && (copied = null), 1400);
    } catch (e) {
      app.toast("error", "Couldn't copy", errorText(e));
    }
  }
</script>

{#snippet codeRow(s: Snippet)}
  <div class="group flex items-center gap-4 border-b border-line py-2">
    <dt class="w-56 shrink-0 text-[13px] text-muted">{s.label}</dt>
    <dd class="selectable m-0 min-w-0 flex-1 truncate font-mono text-[12px]" title={s.code}>{s.code}</dd>
    <button class="tool opacity-0 group-hover:opacity-100 focus-visible:opacity-100" onclick={() => copy(s.code)}>
      {#if copied === s.code}<Check size={14} class="text-success" /> Copied{:else}<Copy size={14} /> Copy{/if}
    </button>
  </div>
{/snippet}

<div class="flex h-full min-h-0 flex-col">
  <!-- view bar -->
  <div class="flex h-11 shrink-0 items-center gap-2 border-b border-line pr-2 pl-5">
    <h1 class="min-w-0 truncate text-[13px] font-semibold" title={env.name}>{env.name}</h1>
    <span class="shrink-0 text-[13px] text-subtle max-[700px]:hidden">{KIND_SINGULAR[env.kind]}</span>
    <div class="flex-1"></div>
    <button class="tool" onclick={() => app.showInFolder(env.root)} title="Open in file manager">
      <FolderOpen size={14} /><span class="max-[820px]:hidden">Show in folder</span>
    </button>
    <button class="tool" onclick={() => app.copy(project, "Project path")} title="Copy project path, as R writes it">
      <Copy size={14} /><span class="max-[820px]:hidden">Copy path</span>
    </button>
  </div>

  <!-- facts -->
  <div class="shrink-0 px-5 pt-4 pb-3">
    <div class="selectable truncate font-mono text-[12px] text-muted" title={env.root}>{shortPath(env.root, home)}</div>
    <dl class="mt-3 flex flex-wrap gap-x-8 gap-y-2">
      {#each facts as f (f.label)}
        <div class="min-w-0">
          <dt class="text-[11.5px] text-subtle">{f.label}</dt>
          <dd class="selectable m-0 max-w-[340px] truncate text-[13px]" title={f.title ?? f.value}>{f.value}</dd>
        </div>
      {/each}
    </dl>
  </div>

  <!-- tabs -->
  <div class="flex shrink-0 gap-4 border-b border-line px-5" role="tablist">
    {#each tabs as t (t.id)}
      <button
        role="tab"
        aria-selected={tab === t.id}
        onclick={() => (app.tab = t.id)}
        class="-mb-px flex h-8 items-center gap-1.5 border-b-[1.5px] text-[13px] transition-colors
          {tab === t.id ? 'border-fg text-fg' : 'border-transparent text-muted hover:text-fg'}"
      >
        {t.label}
        {#if t.count != null}<span class="text-subtle">{t.count}</span>{/if}
      </button>
    {/each}
  </div>

  <div class="min-h-0 flex-1">
    {#if tab === "packages"}
      <div class="flex h-full min-h-0 flex-col">
        <div class="flex h-10 shrink-0 items-center gap-0.5 px-3">
          <label class="mr-1 flex h-7 w-[220px] min-w-0 items-center gap-1.5 rounded-[5px] px-2 text-subtle hover:bg-hover focus-within:bg-hover">
            <Search size={13} class="shrink-0" />
            <input
              bind:value={filter}
              class="min-w-0 flex-1 bg-transparent text-[13px] text-fg outline-none placeholder:text-subtle"
              placeholder="Filter packages"
              spellcheck="false"
            />
            {#if filter}
              <button class="hover:text-fg" aria-label="Clear filter" onclick={() => (filter = "")}><X size={13} /></button>
            {/if}
          </label>
          <div class="flex-1"></div>
          <span class="pr-2 text-[12px] text-subtle">
            {#if info}{outOfStep ? `${plural(outOfStep, "package")} out of step with renv.lock` : "Library matches renv.lock"}{/if}
          </span>
        </div>

        <div class="grid shrink-0 grid-cols-[minmax(0,1fr)_110px_110px_minmax(0,1fr)] border-y border-line text-[12px] text-muted">
          <div class="flex h-7 items-center pl-5">Name</div>
          <div class="flex h-7 items-center px-3">renv.lock</div>
          <div class="flex h-7 items-center px-3">Installed</div>
          <div class="flex h-7 items-center px-3">Source</div>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto" role="grid" aria-label="Packages">
          {#if error}
            <div class="px-5 py-6">
              <div class="flex items-center gap-1.5 text-[13px] font-medium"><TriangleAlert size={14} class="text-danger" /> Couldn't read this project</div>
              <p class="selectable mt-1 max-w-xl font-mono text-[12px] text-muted">{error}</p>
            </div>
          {:else if !info}
            <p class="px-5 py-3 text-[13px] text-subtle">Reading renv.lock…</p>
          {:else}
            {#each info.warnings as w (w)}
              <p class="flex items-center gap-1.5 px-5 py-2 text-[13px] text-muted"><TriangleAlert size={14} class="shrink-0 text-danger" /> {w}</p>
            {/each}
            {#if !rows.length}
              <p class="px-5 py-3 text-[13px] text-subtle">{filter ? `No package matches “${filter}”.` : "No packages recorded or installed."}</p>
            {/if}
            {#each rows as pkg (pkg.name)}
              {@const st = status(pkg)}
              <div role="row" class="grid h-7 grid-cols-[minmax(0,1fr)_110px_110px_minmax(0,1fr)] items-center text-[13px] hover:bg-hover" title={STATUS_TEXT[st] || undefined}>
                <div class="truncate pr-3 pl-5">{pkg.name}</div>
                <div class="selectable truncate px-3 text-muted">{pkg.locked ?? "—"}</div>
                <div class="selectable truncate px-3 {st === 'ok' ? 'text-muted' : st === 'withR' ? 'text-subtle' : 'text-accent-fg'}">
                  {pkg.installed ?? (st === "withR" ? "with R" : "not installed")}
                </div>
                <div class="truncate px-3 text-subtle">{pkg.source ?? (st === "unrecorded" ? "not in renv.lock" : "")}</div>
              </div>
            {/each}
          {/if}
        </div>

        <div class="flex h-9 shrink-0 items-center border-t border-line px-5 text-[12px] text-subtle">
          Read-only. Change packages in R: see Manage in R.
        </div>
      </div>
    {:else if tab === "activate"}
      <div class="h-full overflow-y-auto px-5 py-4">
        <p class="text-[13px] text-muted">
          {#if !info || info.autoload}
            renv turns itself on when R starts in this folder. In Positron or RStudio, open the folder (File › Open Folder) and R
            starts with this project's library.
          {:else}
            Auto-load is off for this project, so opening the folder starts R with your normal library. Load the project from
            any R session, or turn auto-load back on.
          {/if}
        </p>
        <dl class="mt-3 border-t border-line">
          {#each activate as s (s.code)}{@render codeRow(s)}{/each}
        </dl>
        <p class="mt-3 text-[12px] text-subtle">
          When it is active, the first library path ends in <span class="font-mono">renv/library/…</span> inside this folder.
        </p>
      </div>
    {:else}
      <div class="h-full overflow-y-auto px-5 py-4">
        <p class="text-[13px] text-muted">Run these in R while the project is active (see Activate).</p>
        {#each manage as group (group.title)}
          <h2 class="mt-4 text-[12px] font-semibold text-subtle">{group.title}</h2>
          <dl class="mt-1 border-t border-line">
            {#each group.items as s (s.code)}{@render codeRow(s)}{/each}
          </dl>
        {/each}
        <p class="mt-2 text-[12px] text-subtle">After installing, updating or removing, run renv::snapshot() to record the change.</p>

        <h2 class="mt-6 text-[12px] font-semibold text-subtle">Remove renv from this project</h2>
        <p class="mt-1 text-[13px] text-muted">
          Your scripts and data stay. This deletes <span class="font-mono">renv/</span> (the project library),
          <span class="font-mono">renv.lock</span> and the renv line in <span class="font-mono">.Rprofile</span>. Packages
          stay in renv's shared cache for your other projects.
        </p>
        <dl class="mt-2 border-t border-line">
          {@render codeRow({ label: "Remove renv, keep files", code: removeAll })}
          {@render codeRow({ label: "Only stop auto-loading", code: stopOnly })}
        </dl>
      </div>
    {/if}
  </div>
</div>
