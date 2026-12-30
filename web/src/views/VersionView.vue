<template>
  <div class="h-full flex min-h-0">
    <!-- 文件版本组列表（L1 聚览） -->
    <div class="w-80 border-r border-gray-200 overflow-auto p-3 group-panel">
      <div class="flex items-center gap-2 mb-2">
        <span class="text-xs text-[color:var(--ink-3)] tracking-widest">版本组（按路径聚类）</span>
        <el-button class="ml-auto" size="small" type="primary" :loading="snapping" @click="snapshotNow">立即快照</el-button>
      </div>
      <div v-if="!groups.length" class="text-xs text-gray-400 mt-6 leading-6">
        暂无版本。两种方式开始：<br />
        ① 设置页配置受管目录，文件修改时自动快照；<br />
        ② 点上方「立即快照」对受管目录手动快照。
      </div>
      <div
        v-for="g in groups"
        :key="g.abs_path"
        class="p-2.5 mb-2 rounded-lg border cursor-pointer gcard transition-colors"
        :class="g.abs_path === currentPath ? 'gcard-on' : 'gcard-off'"
        @click="selectFile(g.abs_path)"
      >
        <div class="flex items-center gap-2">
          <span class="serif-title text-[13px] truncate" :title="g.abs_path">{{ fileName(g.abs_path) }}</span>
        </div>
        <div class="text-xs text-[color:var(--ink-3)] mt-1 num-tab">{{ g.version_count }} 个版本 · 最新 {{ fmtTime(g.latest_at) }}</div>
        <div class="text-xs text-[color:var(--ink-3)] mt-0.5 num-tab">{{ fmtSize(g.latest_size) }} · {{ g.latest_hash.slice(0, 8) }}</div>
      </div>
    </div>

    <!-- 时间线详情 -->
    <div class="flex-1 min-w-0 p-4 overflow-auto">
      <div class="flex items-center gap-3 mb-1">
        <h3 class="serif-title text-[15px] truncate">{{ currentPath || '选择左侧文件查看版本时间线' }}</h3>
        <div class="ml-auto flex gap-2 shrink-0">
          <el-button size="small" :disabled="selected.length < 2" @click="doDiff">对比所选（{{ selected.length }}）</el-button>
        </div>
      </div>
      <div class="text-xs text-[color:var(--ink-3)] mb-4 flex items-center gap-3">
        <span class="truncate">快照库：{{ stats.root || '加载中' }} · {{ stats.blobs ?? '-' }} blob / {{ fmtSize(stats.bytes ?? 0) }} · {{ stats.snapshots ?? '-' }} 次快照</span>
        <el-button class="ml-auto shrink-0" size="small" text @click="doGc(true)">清理…</el-button>
      </div>

      <el-checkbox-group v-model="selected">
        <el-timeline class="pl-1">
          <el-timeline-item
            v-for="(v, i) in history"
            :key="v.id"
            :timestamp="fmtTime(v.taken_at) + ' · ' + triggerLabel(v.trigger)"
            :type="i === 0 ? 'primary' : undefined"
            :hollow="i !== 0"
            placement="top"
          >
            <template #dot>
              <span v-if="i === 0" class="ink-spot vdot-latest"></span>
            </template>
            <div class="p-3 rounded-lg border mb-1 tcard transition-shadow" :class="i === 0 ? 'tcard-latest' : 'tcard-plain'">
              <div class="flex items-center gap-2 flex-wrap">
                <el-checkbox :label="v.id" :value="v.id">{{ '' }}</el-checkbox>
                <span class="serif-title vtag">v{{ history.length - i }}</span>
                <el-tag v-if="i === 0" size="small" type="primary">最新版</el-tag>
                <el-tag size="small" :type="triggerTag(v.trigger)" effect="plain">{{ triggerLabel(v.trigger) }}</el-tag>
                <span class="text-xs text-[color:var(--ink-3)] ml-auto hash-mono">BLAKE3 {{ v.blob_hash.slice(0, 12) }}</span>
              </div>
              <div class="text-xs text-[color:var(--ink-3)] mt-1 text-ellipsis" :title="v.abs_path">{{ v.abs_path }}</div>
              <div class="flex items-center gap-3 mt-2 text-xs text-[color:var(--ink-2)]">
                <span class="num-tab">{{ fmtSize(v.size) }}</span>
                <span class="num-tab">mtime {{ fmtTime(v.mtime) }}</span>
                <div class="ml-auto flex gap-1">
                  <el-button size="small" text type="primary" @click="openInExplorer(v.abs_path)">打开位置</el-button>
                  <el-button size="small" text type="warning" :loading="restoring === v.id" @click="doRestore(v)">恢复此版</el-button>
                </div>
              </div>
            </div>
          </el-timeline-item>
        </el-timeline>
      </el-checkbox-group>
      <div v-if="currentPath && !history.length" class="text-xs text-gray-400">该路径暂无版本记录。</div>
    </div>

    <!-- 对比弹层 -->
    <el-dialog v-model="diffVisible" :title="`版本对比 · v${diffLabels[0]} → v${diffLabels[1]}`" width="560px" append-to-body>
      <el-descriptions :column="1" border size="small">
        <el-descriptions-item v-for="d in diffLines" :key="d" :label="d.split('：')[0]">{{ d.split('：').slice(1).join('：') || '—' }}</el-descriptions-item>
      </el-descriptions>
      <div class="mt-3 text-xs text-gray-400">恢复旧版前，当前版会自动先入快照（restore-before），恢复动作永不丢数据。</div>
      <template #footer>
        <el-button @click="diffVisible = false">关闭</el-button>
      </template>
    </el-dialog>

    <!-- gc 弹层 -->
    <el-dialog v-model="gcVisible" title="快照库清理" width="480px" append-to-body>
      <div v-if="gcPreview" class="text-sm space-y-1">
        <div>零引用 blob：{{ gcPreview.candidates }} 个（可回收 {{ fmtSize(gcPreview.reclaim_bytes) }}）</div>
        <div>trash 反悔期（7 天）已满待物理删除：{{ gcPreview.trash_expired }} 个</div>
        <div class="text-xs text-gray-400 mt-2">清理分两步：先移入 trash（7 天内可反悔），期满后物理删除。</div>
      </div>
      <template #footer>
        <el-button @click="gcVisible = false">取消</el-button>
        <el-button type="warning" :disabled="!gcPreview || (!gcPreview.candidates && !gcPreview.trash_expired)" @click="doGc(false)">执行清理</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { api, type FileGroup, type GcPreview, type VersionInfo, type VersionStats } from '../api'

const groups = ref<FileGroup[]>([])
const currentPath = ref('')
const history = ref<VersionInfo[]>([])
const selected = ref<number[]>([])
const stats = ref<Partial<VersionStats>>({})
const snapping = ref(false)
const restoring = ref<number | null>(null)
const diffVisible = ref(false)
const diffLabels = ref<[number | string, number | string]>(['', ''])
const diffLines = ref<string[]>([])
const gcVisible = ref(false)
const gcPreview = ref<GcPreview | null>(null)

async function refreshGroups() {
  try {
    groups.value = await api.versionListFiles()
    if (groups.value.length && !currentPath.value) await selectFile(groups.value[0].abs_path)
  } catch (e) {
    // 快照库未就绪（首启未建库等）：空态引导
    groups.value = []
    console.warn('[versions] list failed:', e)
  }
  try {
    stats.value = await api.versionStats()
  } catch { /* 同上 */ }
}

async function selectFile(p: string) {
  currentPath.value = p
  selected.value = []
  history.value = await api.versionFileHistory(p).catch(() => [])
}

async function snapshotNow() {
  // 快照范围 = 后端受管目录；此处传受管目录本身
  const dirs = stats.value.managed_dirs ?? []
  if (!dirs.length) {
    ElMessage.warning('尚未配置受管目录——请到「设置 → 版本库」添加')
    return
  }
  snapping.value = true
  try {
    const rep = await api.versionSnapshotNow(dirs)
    ElMessage.success(`快照 #${rep.snapshot_id}：${rep.captured} 项入档（${rep.new_blobs} 新 / ${rep.reused_blobs} 复用，${rep.seconds.toFixed(1)}s）`)
    await refreshGroups()
  } catch (e) {
    ElMessage.error(String(e))
  } finally {
    snapping.value = false
  }
}

async function doRestore(v: VersionInfo) {
  try {
    await ElMessageBox.confirm(
      `将把「${fileName(v.abs_path)}」恢复到 ${fmtTime(v.taken_at)} 的版本（v${history.value.length - history.value.indexOf(v)}）。当前内容会先自动快照，不会丢失。`,
      '恢复确认',
      { confirmButtonText: '恢复', cancelButtonText: '取消', type: 'warning' },
    )
  } catch {
    return
  }
  restoring.value = v.id
  try {
    await api.versionRestore(v.id, v.abs_path)
    ElMessage.success('已恢复（恢复前内容已自动入档）')
    await selectFile(currentPath.value)
    await refreshGroups()
  } catch (e) {
    ElMessage.error(String(e))
  } finally {
    restoring.value = null
  }
}

async function doDiff() {
  const [a, b] = selected.value
  const va = history.value.find((v) => v.id === a)!
  const vb = history.value.find((v) => v.id === b)!
  diffLabels.value = [`v${history.value.length - history.value.indexOf(va)}`, `v${history.value.length - history.value.indexOf(vb)}`]
  try {
    diffLines.value = await api.versionDiff(a, b)
  } catch (e) {
    ElMessage.error(String(e))
    return
  }
  diffVisible.value = true
}

async function openGc() {
  gcPreview.value = await api.versionGc(true).catch(() => null)
  gcVisible.value = true
}

async function doGc(dry: boolean) {
  if (dry) return openGc()
  try {
    const r = await api.versionGc(false)
    ElMessage.success(`已清理：${r.candidates} 个 blob 移入 trash，${r.trash_expired} 个过期对象物理删除`)
    gcVisible.value = false
  } catch (e) {
    ElMessage.error(String(e))
  }
}

function openInExplorer(p: string) {
  api.revealInExplorer(p).catch((e) => ElMessage.error(String(e)))
}

function fileName(p: string) {
  return p.split('\\').pop() || p
}
function fmtSize(n: number): string {
  if (n == null) return '-'
  if (n < 1024) return `${n} B`
  if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1073741824) return `${(n / 1048576).toFixed(1)} MB`
  return `${(n / 1073741824).toFixed(2)} GB`
}
function fmtTime(ts: number): string {
  if (!ts) return '-'
  const d = new Date(ts * 1000)
  const p = (x: number) => String(x).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
}
function triggerLabel(t: string): string {
  return { manual: '手动快照', auto: '自动快照', 'restore-before': '恢复前存档' }[t] ?? t
}
function triggerTag(t: string): string {
  return { manual: 'primary', auto: 'success', 'restore-before': 'warning' }[t] ?? 'info'
}

onMounted(refreshGroups)
defineExpose({ openGc, refreshGroups })
</script>

<style scoped>
/* 素笺对齐：分组卡 + 时间线卡片 + 墨晕节点（S7 全稿唯一高光） */
.group-panel {
  background: var(--panel);
  border-color: var(--line-soft);
}
.gcard {
  background: var(--panel);
  border-color: var(--line);
  box-shadow: var(--sh-1);
}
.gcard:hover {
  border-color: var(--moss-300);
}
.gcard-on {
  border-color: var(--moss-500) !important;
  background: var(--moss-50);
  box-shadow: var(--sh-1), 0 0 0 1px var(--moss-500);
}
.gcard-off {
  border-color: var(--line);
}
.tcard {
  background: var(--panel);
  border-color: var(--line);
  box-shadow: var(--sh-1);
}
.tcard-latest {
  border-color: var(--moss-300);
  box-shadow: var(--sh-1), 0 2px 10px rgba(107, 125, 90, 0.1);
}
.vtag {
  font-size: var(--fs-11);
  color: var(--ink);
  background: var(--panel-2);
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 1px 9px;
  font-variant-numeric: lining-nums tabular-nums;
}
.hash-mono {
  font-family: var(--font-mono);
}
.num-tab {
  font-variant-numeric: tabular-nums;
}
/* S7 墨晕节点：最新版专属，苔绿径向 + 双层光晕 */
.vdot-latest {
  display: inline-block;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: radial-gradient(circle at 38% 32%, var(--moss-500), var(--moss-700));
  box-shadow:
    0 0 0 4px var(--moss-100),
    0 0 0 5px rgba(110, 122, 98, 0.15);
}
</style>
