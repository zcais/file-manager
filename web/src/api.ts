// Tauri bridge：commands + events（前端唯一的数据通道）
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Hit {
  frn: string; // "vol:frn" 复合标识（多卷 + >2^53 精度安全）
  parent: string;
  name: string;
  is_dir: boolean;
  path: string | null;
  size: number;
  mtime: number;
}

export interface ChildRow {
  frn: string; // "vol:frn" 复合标识（多卷 + >2^53 精度安全）
  parent: string;
  name: string;
  is_dir: boolean;
  size: number;
  mtime: number;
  items: number | null;
}

export interface VolStatus {
  vol: number;
  root: string;
  rows: number;
}

export interface StatsFile {
  frn: string;
  path: string | null;
  name: string;
  size: number;
  mtime: number;
  root: string;
}

export interface VolumeStat {
  vol: number;
  root: string;
  total_size: number;
  files: number;
  dirs: number;
}

export interface ExtStat {
  ext: string;
  total_size: number;
  count: number;
}

export interface IndexStatus {
  indexed: number;
  db_rows: number;
  volume: string;
  listening: boolean;
  volumes: VolStatus[];
}

export interface LastRebuildInfo {
  count: number;
  seconds: number;
  route: string;
  finished_at: number; // unix 秒
}

export interface IndexStatusLite {
  indexed: number;
  listening: boolean;
  process_ws_mb: number;
  rebuilding: boolean;
  last_rebuild: LastRebuildInfo | null;
}

export type FsChange =
  | { Created: { frn: number; parent: number; name: string; is_dir: boolean } }
  | { Deleted: { frn: number; parent: number; name: string; is_dir: boolean } }
  | { Renamed: { frn: number; parent: number; old: string; new: string; is_dir: boolean } }
  | { Modified: { frn: number; parent: number; name: string; is_dir: boolean } }
  | { JournalWrap: null };

export const api = {
  search: (query: string, limit = 200) =>
    invoke<Hit[]>("search_files", { query, limit }),
  listChildren: (parentFrn: string) =>
    invoke<ChildRow[]>("list_children", { parentFrn }),
  pathOf: (frn: string) => invoke<string>("path_of", { frn }),  resolvePath: (path: string) => invoke<string>("resolve_path", { path }),
  resolvePathChain: (path: string) =>
    invoke<{ frn: string; name: string }[]>("resolve_path_chain", { path }),
  status: () => invoke<IndexStatus>("index_status"),
  statusLite: () => invoke<IndexStatusLite>("index_status_lite"),
  rebuild: () => invoke<string>("rebuild_index"),
  excludesGet: () => invoke<string[]>("excludes_get"),
  excludesSet: (rules: string[]) => invoke<number>("excludes_set", { rules }),
  pinyinGet: () => invoke<boolean>("pinyin_get"),
  pinyinSet: (on: boolean) => invoke<void>("pinyin_set", { on }),
  // ---- 空间分析（FR-11）----
  statsTopFiles: (volume?: string, limit = 50) =>
    invoke<StatsFile[]>("stats_top_files", { volume: volume ?? null, limit }),
  statsVolumes: () => invoke<VolumeStat[]>("stats_volumes"),
  statsExts: (limit = 20) => invoke<ExtStat[]>("stats_exts", { limit }),
  // ---- 版本管理（T6）----
  versionListSnapshots: () => invoke<SnapshotInfo[]>("version_list_snapshots"),
  versionListFiles: (limit = 200) =>
    invoke<FileGroup[]>("version_list_files", { limit }),
  versionFileHistory: (absPath: string) =>
    invoke<VersionInfo[]>("version_file_history", { absPath }),
  versionSnapshotNow: (paths: string[]) =>
    invoke<SnapReport>("version_snapshot_now", { paths }),
  versionRestore: (versionId: number, target: string) =>
    invoke<string>("version_restore", { versionId, target }),
  versionGc: (dryRun: boolean) =>
    invoke<GcPreview>("version_gc", { dryRun }),
  versionDiff: (v1: number, v2: number) =>
    invoke<string[]>("version_diff", { v1, v2 }),
  versionStats: () => invoke<VersionStats>("version_stats"),
  versionSetManagedDirs: (dirs: string[]) =>
    invoke<number>("version_set_managed_dirs", { dirs }),
  revealInExplorer: (path: string) => invoke<void>("reveal_in_explorer", { path }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  deleteToTrash: (path: string, frn?: string, isDir?: boolean) =>
    invoke<void>("delete_to_trash", { path, frn: frn ?? null, isDir: isDir ?? null }),
  renamePath: (path: string, newName: string, frn?: string) =>
    invoke<string>("rename_path", { path, newName, frn: frn ?? null }),
  dedupeScan: (roots: string[]) => invoke<DupGroupDto[]>("dedupe_scan", { roots }),
  dedupeLinkGroup: (keep: DupPathDto, dups: DupPathDto[]) =>
    invoke<{ linked: string[]; failed: [string, string][] }>("dedupe_link_group", { keep, dups }),
  usnDiagnose: () => invoke<UsnDiagnosis>("usn_diagnose"),
  tagsSet: (frn: string, tags: string[]) => invoke<void>("tags_set", { frn, tags }),
  tagsGet: (frn: string) => invoke<string[]>("tags_get", { frn }),
  tagsAll: () => invoke<{ frn: string; tags: string[] }[]>("tags_all"),
  favoritesSet: (paths: string[]) => invoke<void>("favorites_set", { paths }),
  favoritesGet: () => invoke<string[]>("favorites_get"),
}

export interface UsnProbe {
  name: string;
  ok: boolean;
  last_error: number;
}
export interface UsnDiagnosis {
  probes: UsnProbe[];
  read_open: boolean;
  read_error: number;
  fsutil_ok: boolean;
  verdict: "ok" | "gated" | "unavailable";
};

export interface DupPathDto {
  path: string;
  size: number;
  mtime: number;
}
export interface DupGroupDto {
  hash: string;
  size: number;
  waste_bytes: number;
  paths: DupPathDto[];
}

export interface SnapshotInfo {
  id: number;
  taken_at: number;
  trigger: string; // manual / auto / restore-before
  file_count: number;
  total_bytes: number;
  skipped: number;
}
export interface VersionInfo {
  id: number;
  snapshot_id: number;
  taken_at: number;
  trigger: string;
  rel_path: string;
  abs_path: string;
  frn: number | null;
  size: number;
  mtime: number;
  blob_hash: string;
}
export interface FileGroup {
  abs_path: string;
  version_count: number;
  latest_at: number;
  latest_size: number;
  latest_hash: string;
}
export interface SnapReport {
  snapshot_id: number;
  captured: number;
  skipped: number;
  new_blobs: number;
  reused_blobs: number;
  total_bytes: number;
  seconds: number;
}
export interface GcPreview {
  candidates: number;
  reclaim_bytes: number;
  trash_expired: number;
}
export interface VersionStats {
  snapshots: number;
  blobs: number;
  bytes: number;
  root: string;
  managed_dirs: string[];
}

export interface RebuildProgress {
  count: number;
  message: string;
}
export interface RebuildDone {
  count: number;
  seconds: number;
  route: string;
}

export const events = {
  onChanged: (cb: (changes: FsChange[]) => void): Promise<UnlistenFn> =>
    listen<FsChange[]>("fs://changed", (e) => cb(e.payload)),
  onMonitorReady: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("fs://monitor-ready", (e) => cb(e.payload)),
  onMonitorError: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("fs://monitor-error", (e) => cb(e.payload)),
  onRebuildProgress: (cb: (p: RebuildProgress) => void): Promise<UnlistenFn> =>
    listen<RebuildProgress>("fs://rebuild-progress", (e) => cb(e.payload)),
  onRebuildDone: (cb: (d: RebuildDone) => void): Promise<UnlistenFn> =>
    listen<RebuildDone>("fs://rebuild-done", (e) => cb(e.payload)),
  onRebuildError: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("fs://rebuild-error", (e) => cb(e.payload)),
  onRebuildBusy: (cb: (busy: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>("fs://rebuild-busy", (e) => cb(e.payload)),
  onVersionAuto: (cb: (v: { snapshotId: number; captured: number; path: string }) => void): Promise<UnlistenFn> =>
    listen<{ snapshotId: number; captured: number; path: string }>("fs://version-auto", (e) => cb(e.payload)),
};
