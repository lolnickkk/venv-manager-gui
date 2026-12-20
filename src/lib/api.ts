import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type EnvKind = "venv" | "conda" | "uv" | "pyenv" | "system" | "renv";

export interface PythonEnv {
  id: string;
  name: string;
  python: string;
  root: string;
  kind: EnvKind;
  source: string;
  version: string | null;
  isVenv: boolean;
  deletable: boolean;
}

export interface Package {
  name: string;
  version: string;
  latest: string | null;
}

export interface EnvDetails {
  version: string;
  implementation: string;
  architecture: string;
  prefix: string;
  basePrefix: string;
  freeThreaded: boolean;
}

/** One package of an renv project: recorded in renv.lock and/or installed. */
export interface RenvPackage {
  name: string;
  locked: string | null;
  installed: string | null;
  source: string | null;
  /** "base" or "recommended": comes with R, not in the project library. */
  priority: string | null;
}

export interface RenvInfo {
  rVersion: string | null;
  bioconductor: string | null;
  repositories: string[];
  lockfile: string | null;
  lockModified: number | null;
  library: string | null;
  autoload: boolean;
  packages: RenvPackage[];
  warnings: string[];
}

export interface EnvMeta {
  sizeBytes: number | null;
  created: number | null;
}

export interface Cmd {
  argv: string[];
  title: string;
}

export interface ShellCommand {
  shell: string;
  command: string;
}

export interface Tools {
  uv: string | null;
  pyenv: string | null;
  conda: string | null;
}

export interface Defaults {
  home: string;
  venvHome: string;
  platform: string;
  scriptsDir: string;
  exeSuffix: string;
  pathSeparator: string;
}

export interface CreateRequest {
  name: string;
  location: string;
  interpreter: string;
  seedPip: boolean;
  systemSitePackages: boolean;
  packages: string[];
}

export interface CreatePlan {
  target: string;
  commands: Cmd[];
}

export interface JobOutput {
  jobId: number;
  text: string;
  stream: "stdout" | "stderr" | "cmd" | "error";
}

export interface JobDone {
  jobId: number;
  ok: boolean;
  cancelled: boolean;
  elapsedMs: number;
}

const real = {
  defaults: () => invoke<Defaults>("defaults"),
  tools: (refresh = false) => invoke<Tools>("tools", { refresh }),
  discover: (scanDirs: string[], scanHome: boolean) =>
    invoke<PythonEnv[]>("discover_envs", { scanDirs, scanHome }),
  details: (python: string) => invoke<EnvDetails>("env_details", { python }),
  meta: (root: string, measure: boolean) => invoke<EnvMeta>("env_meta", { root, measure }),
  packages: (python: string, outdated = false) =>
    invoke<Package[]>("list_packages", { python, outdated }),
  activation: (env: PythonEnv) => invoke<ShellCommand[]>("activation", { env }),
  renvInfo: (root: string) => invoke<RenvInfo>("renv_info", { root }),
  planCreate: (request: CreateRequest) => invoke<CreatePlan>("plan_create", { request }),
  packageCommand: (action: "install" | "upgrade" | "uninstall", python: string, names: string[]) =>
    invoke<Cmd>("package_command", { action, python, names }),
  runJob: (commands: Cmd[]) => invoke<number>("run_job", { commands }),
  cancelJob: (id: number) => invoke<void>("cancel_job", { id }),
  deleteEnv: (root: string) => invoke<void>("delete_env", { root }),
  showInFolder: (path: string) => invoke<void>("show_in_folder", { path }),
  exportRequirements: (python: string, path: string) =>
    invoke<void>("export_requirements", { python, path }),
};

export const inTauri = "__TAURI_INTERNALS__" in window;

// In a plain browser (dev preview only) use sample data instead of the backend.
export const api: typeof real = inTauri || !import.meta.env.DEV ? real : ((await import("./mock")).mock as unknown as typeof real);

export function onJobOutput(cb: (e: JobOutput) => void): Promise<UnlistenFn> {
  if (!inTauri) return Promise.resolve(() => {});
  return listen<JobOutput>("job-output", (e) => cb(e.payload));
}

export function onJobDone(cb: (e: JobDone) => void): Promise<UnlistenFn> {
  if (!inTauri) return Promise.resolve(() => {});
  return listen<JobDone>("job-done", (e) => cb(e.payload));
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
