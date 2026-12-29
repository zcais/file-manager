// Tauri bridge：commands + events（前端唯一的数据通道）
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Hit {
  frn: number;
  parent: number;
  name: string;
  is_dir: boolean;
  path: string | null;
}

export interface ChildRow {
  frn: number;
  parent: number;
  name: string;
  is_dir: boolean;
  size: number;
  mtime: number;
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
  status: () => invoke<IndexStatus>("index_status"),
};

export const events = {
  onChanged: (cb: (changes: FsChange[]) => void): Promise<UnlistenFn> =>
    listen<FsChange[]>("fs://changed", (e) => cb(e.payload)),
  onMonitorReady: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("fs://monitor-ready", (e) => cb(e.payload)),
  onMonitorError: (cb: (msg: string) => void): Promise<UnlistenFn> =>
    listen<string>("fs://monitor-error", (e) => cb(e.payload)),
};
