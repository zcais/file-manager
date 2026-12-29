// Tauri bridge：commands + events（前端唯一的数据通道）
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Hit {
  frn: number;
  parent: number;
  name: string;
  is_dir: boolean;
  path: string | null;
  size: number;
  mtime: number;
}

export interface ChildRow {
  frn: number;
  parent: number;
  name: string;
  is_dir: boolean;
  size: number;
  mtime: number;
  items: number | null; // 目录直接子项数（文件为 null）
}

export interface IndexStatus {
  indexed: number;
  db_rows: number;
  volume: string;
  listening: boolean;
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
  listChildren: (parentFrn: number) =>
    invoke<ChildRow[]>("list_children", { parentFrn }),
  pathOf: (frn: number) => invoke<string>("path_of", { frn }),
  resolvePath: (path: string) => invoke<number>("resolve_path", { path }),
  resolvePathChain: (path: string) =>
    invoke<{ frn: number; name: string }[]>("resolve_path_chain", { path }),
  status: () => invoke<IndexStatus>("index_status"),
  rebuild: () => invoke<string>("rebuild_index"),
};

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
};
