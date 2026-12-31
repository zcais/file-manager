<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-hidden">
    <!-- 过滤器条：类型过滤真实生效（前端对已返回结果过滤） -->
    <div class="flex items-center gap-2">
      <el-select v-model="tagFilter" size="small" class="w-32" clearable placeholder="标签">
        <el-option v-for="t in allTags" :key="t" :label="t" :value="t" />
      </el-select>
      <el-select v-model="extFilter" size="small" class="w-28" clearable placeholder="类型">
        <el-option v-for="e in ['docx', 'pdf', 'xlsx', 'html', '全部']" :key="e" :label="e" :value="e" />
      </el-select>
      <span class="ml-auto text-xs text-[color:var(--ink-3)]">
        命中 <b class="text-[color:var(--moss-600)]">{{ total }}</b> 项
        <template v-if="extFilter && extFilter !== '全部'"> · 类型 {{ extFilter }}：{{ filteredRows.length }}</template>
      </span>
    </div>

    <!-- FR-13 批量操作工具条 -->
    <div class="flex items-center gap-2">
      <el-button size="small" :disabled="!selected.length || batchRunning" type="danger" plain @click="batchDelete">
        批量删除（{{ selected.length }}）
      </el-button>
      <el-button size="small" :disabled="!filteredRows.length" @click="exportCsv">导出 CSV</el-button>
      <span v-if="batchRunning" class="text-xs text-[color:var(--warn)]">批量删除进行中…</span>
    </div>

    <!-- 结果表：文件名/路径/大小/类型/修改时间（FRN 为内部标识不再占用列） -->
    <el-table v-loading="loading" :data="filteredRows" size="small" class="flex-1 search-table" highlight-current-row @selection-change="onSelChange" @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
      <el-table-column type="selection" width="36" />
      <el-table-column label="文件名" min-width="280" sortable :sort-method="byName">
        <template #default="{ row }">
          <div class="flex items-center gap-2">
            <el-icon :size="16" :color="row.is_dir ? '#e6a23c' : extColor(row.name)">
              <FolderOpened v-if="row.is_dir" />
              <Document v-else />
            </el-icon>
            <span class="text-ellipsis" v-html="highlight(row.name)"></span>
          <el-tag v-for="t in rowTags(row)" :key="t" size="small" effect="plain" class="ml-1">{{ t }}</el-tag>
          </div>
        </template>
      </el-table-column>
      <el-table-column label="路径" min-width="340" show-overflow-tooltip>
        <template #default="{ row }">
          <span v-if="row.path" class="text-[12px] text-[color:var(--ink-3)]">{{ row.path }}</span>
          <span v-else class="text-[12px] text-gray-400">路径待索引补全</span>
        </template>
      </el-table-column>
      <el-table-column label="大小" width="100" sortable :sort-method="bySize">
        <template #default="{ row }">
          <span v-if="row.is_dir" class="text-gray-400">—</span>
          <span v-else class="num-tab">{{ fmtSize(row.size) }}</span>
        </template>
      </el-table-column>
      <el-table-column label="类型" width="90" sortable :sort-method="byExt">
        <template #default="{ row }">
          <span v-if="row.is_dir" class="text-gray-500">文件夹</span>
          <span v-else class="uppercase">{{ extOf(row.name) || '文件' }}</span>
        </template>
      </el-table-column>
      <el-table-column label="修改时间" width="160" sortable :sort-method="byTime">
        <template #default="{ row }"><span class="num-tab">{{ fmtTime(row.mtime) }}</span></template>
      </el-table-column>
      <template #empty>{{ props.query ? '无匹配结果' : '输入关键词开始检索' }}</template>
    </el-table>

    <!-- 右键菜单（FR-09） -->
    <teleport to="body">
      <div
        v-if="ctx"
        class="ctx-menu fixed z-[3000] w-44 rounded-md border border-gray-200 bg-white shadow-lg py-1 text-sm select-none"
        :style="{ left: ctx.x + 'px', top: ctx.y + 'px' }"
      >
        <div
          v-for="m in ctxMenuItems"
          :key="m.label"
          class="px-3 py-1.5 hover:bg-gray-100 cursor-pointer flex items-center gap-2"
          :class="m.danger ? 'text-red-500' : ''"
          @click.stop="m.run()"
        >
          {{ m.label }}
        </div>
      </div>
    </teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { Document, FolderOpened } from '@element-plus/icons-vue'
import { api, events, type FsChange, type Hit } from '../api'

const props = defineProps<{ query: string }>()

const extFilter = ref('')
const tagFilter = ref('')
const allTags = ref<string[]>([])
const tagMap = ref<Record<string, string[]>>({})

function rowTags(row: { frn: string }): string[] {
  const t = tagMap.value[row.frn] ?? []
  return t
}
// FR-13 批量操作
const selected = ref<Hit[]>([])
const batchRunning = ref(false)
function onSelChange(rows: Hit[]) {
  selected.value = rows
}
async function batchDelete() {
  if (!selected.value.length || batchRunning.value) return
  const paths = selected.value.map((r) => r.path).filter(Boolean) as string[]
  if (!paths.length) {
    ElMessage.warning('选中项缺少路径（索引未就绪），无法删除')
    return
  }
  try {
    await ElMessageBox.confirm(
      `确定将选中的 ${paths.length} 项移入回收站？\n（目录将连同其内容一起删除）`,
      '批量删除确认',
      { confirmButtonText: `移入回收站（${paths.length} 项）`, cancelButtonText: '取消', type: 'warning' },
    )
  } catch {
    return
  }
  batchRunning.value = true
  let ok = 0
  let fail = 0
  try {
    for (const r of [...selected.value]) {
      if (!r.path) continue
      try {
        await api.deleteToTrash(r.path, r.frn, r.is_dir)
        ok++
        rows.value = rows.value.filter((x) => x.frn !== r.frn)
      } catch {
        fail++
      }
      total.value = Math.max(0, total.value - 1)
    }
    if (fail) ElMessage.warning(`完成：${ok} 成功 / ${fail} 失败`)
    else ElMessage.success(`已移入回收站 ${ok} 项`)
  } finally {
    batchRunning.value = false
    selected.value = []
  }
}
function exportCsv() {
  const data = filteredRows.value
  if (!data.length) {
    ElMessage.warning('当前无结果可导出')
    return
  }
  const head = 'name,path,size,mtime,is_dir\n'
  const body = data
    .map((r) => {
      const path = r.path ? '"' + r.path.replace(/"/g, '""') + '"' : '""'
      return `"${r.name.replace(/"/g, '""')}",${path},${r.size ?? 0},${r.mtime ?? 0},${r.is_dir ? 1 : 0}`
    })
    .join('\n')
  // BOM：Excel 直接打开不乱码
  const blob = new Blob(['\ufeff' + head + body], { type: 'text/csv;charset=utf-8' })
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob)
  a.download = `search-export-${new Date().toISOString().slice(0, 19).replace(/[T:]/g, '-')}.csv`
  a.click()
  URL.revokeObjectURL(a.href)
  ElMessage.success(`已导出 ${data.length} 行`)
}
const rows = ref<Hit[]>([])
const total = ref(0)
const loading = ref(false)
let debounce: ReturnType<typeof setTimeout> | undefined

async function doSearch(q: string) {
  if (!q.trim()) {
    rows.value = []
    total.value = 0
    return
  }
  loading.value = true
  try {
    const hits = await api.search(q, 200)
    rows.value = hits
    total.value = hits.length
  } catch (e) {
    console.error('search failed', e)
    ElMessage.warning('检索失败：' + String(e))
  } finally {
    loading.value = false
  }
}

// 类型过滤：目录不算任何扩展名（选类型时只显示该类型文件）
const filteredRows = computed(() => {
  const wantTag = tagFilter.value
  if ((!extFilter.value || extFilter.value === '全部') && !wantTag) return rows.value
  if (wantTag && (!extFilter.value || extFilter.value === '全部')) {
    return rows.value.filter((r) => (tagMap.value[r.frn] ?? []).includes(wantTag))
  }
  const e = extFilter.value.toLowerCase()
  return rows.value.filter((r) => !r.is_dir && extOf(r.name) === e)
})

// 输入侧 query 由 App 顶栏传入；150ms debounce 后检索
watch(
  () => props.query,
  (q) => {
    clearTimeout(debounce)
    debounce = setTimeout(() => doSearch(q), 150)
  },
  { immediate: true },
)

// 实时变更：任何命中当前关键词的变更触发刷新（400ms 防抖）
let unChanged: (() => void) | undefined
let refreshDebounce: ReturnType<typeof setTimeout> | undefined
onMounted(async () => {
  unChanged = await events.onChanged((changes: FsChange[]) => {
    const relevant = changes.some((c) => {
      const item = c as Record<string, { name?: string }>
      const inner = Object.values(item)[0]
      return typeof inner?.name === 'string' && inner.name.toLowerCase().includes(props.query.toLowerCase())
    })
    if (relevant) {
      clearTimeout(refreshDebounce)
      refreshDebounce = setTimeout(() => doSearch(props.query), 400)
    }
  })
})
onUnmounted(() => {
  unChanged?.()
  clearTimeout(debounce)
})

const extOf = (name: string) => (name.includes('.') ? (name.split('.').pop() || '').toLowerCase() : '')

const extColor = (name: string) => {
  const e = extOf(name)
  return ({ docx: '#2b7cd9', pdf: '#d93025', xlsx: '#1e7145', html: '#e37d00', map: '#909399' } as Record<string, string>)[e] || '#909399'
}

// S4 墨晕高亮：命中词包 <mark>（转义后包）
const escapeHtml = (s: string) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
const highlight = (name: string) => {
  const safe = escapeHtml(name)
  const q = props.query.trim()
  if (!q) return safe
  return safe.replaceAll(escapeHtml(q), `<mark>${escapeHtml(q)}</mark>`)
}

function fmtSize(bytes: number): string {
  if (!bytes) return '—'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let v = bytes
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`
}

function fmtTime(unixSec: number): string {
  if (!unixSec) return '—'
  return new Date(unixSec * 1000).toLocaleString('zh-CN', { hour12: false })
}

const byName = (a: Hit, b: Hit) => a.name.localeCompare(b.name, 'zh')
const bySize = (a: Hit, b: Hit) => a.size - b.size
const byTime = (a: Hit, b: Hit) => a.mtime - b.mtime
const byExt = (a: Hit, b: Hit) => {
  const ea = a.is_dir ? '~folder' : extOf(a.name)
  const eb = b.is_dir ? '~folder' : extOf(b.name)
  return ea.localeCompare(eb)
}

function onRow(row: Hit) {
  document.dispatchEvent(
    new CustomEvent('prototype-select-file', {
      detail: { name: row.name, path: row.path || '', frn: row.frn, size: row.size, mtime: row.mtime, isDir: row.is_dir },
    }),
  )
}

/* 右键菜单：打开 / 定位 / 复制路径 / 重命名 / 删除（FR-09，同 BrowseView 语义） */
const ctx = ref<{ x: number; y: number; row: Hit } | null>(null)
function onRowCtx(row: Hit, _c: unknown, e: MouseEvent) {
  e.preventDefault()
  ctx.value = {
    x: Math.min(e.clientX, window.innerWidth - 190),
    y: Math.min(e.clientY, window.innerHeight - 300),
    row,
  }
}
function closeCtx() {
  ctx.value = null
}
function onWinCtx(e: MouseEvent) {
  if (ctx.value && !(e.target as HTMLElement).closest('.ctx-menu')) closeCtx()
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') closeCtx()
}
onMounted(() => {
  window.addEventListener('click', closeCtx)
  window.addEventListener('contextmenu', onWinCtx)
  window.addEventListener('keydown', onKey)
})
onUnmounted(() => {
  unChanged?.()
  clearTimeout(debounce)
  window.removeEventListener('click', closeCtx)
  window.removeEventListener('contextmenu', onWinCtx)
  window.removeEventListener('keydown', onKey)
})

api.tagsAll().then((items) => {
  const m: Record<string, string[]> = {}
  for (const it of items) m[it.frn] = it.tags
  tagMap.value = m
  allTags.value = [...new Set(Object.values(m).flat())].sort()
}).catch(() => {})

const ctxMenuItems = computed(() => {
  const row = ctx.value?.row
  if (!row) return []
  return [
    {
      label: row.is_dir ? '打开' : '打开',
      danger: false,
      run: async () => {
        closeCtx()
        try {
          await api.openPath(row.path || '')
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '设置标签…',
      danger: false,
      run: async () => {
        closeCtx()
        const cur = tagMap.value[row.frn] ?? []
        try {
          const res = await ElMessageBox.prompt('多个标签用逗号分隔', `标签 — ${row.name}`, {
            confirmButtonText: '保存',
            cancelButtonText: '取消',
            inputValue: cur.join(','),
          })
          const tags = String(res.value || '').split(/[,，]/).map((s) => s.trim()).filter(Boolean)
          await api.tagsSet(row.frn, tags)
          if (tags.length) tagMap.value[row.frn] = tags; else delete tagMap.value[row.frn]
          allTags.value = [...new Set(Object.values(tagMap.value).flat())].sort()
          ElMessage.success('标签已保存')
        } catch { /* cancelled */ }
      },
    },
    {
      label: '在资源管理器中显示',
      danger: false,
      run: async () => {
        closeCtx()
        try {
          await api.revealInExplorer(row.path || '')
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '复制路径',
      danger: false,
      run: () => {
        closeCtx()
        if (!row.path) return
        navigator.clipboard?.writeText(row.path).then(() => ElMessage.success('已复制：' + row.path)).catch(() => {})
      },
    },
    {
      label: '重命名',
      danger: false,
      run: async () => {
        closeCtx()
        if (!row.path) {
          ElMessage.warning('该结果暂无完整路径（请先重建索引）')
          return
        }
        const res = await ElMessageBox.prompt('输入新名称', `重命名：${row.name}`, {
          confirmButtonText: '重命名',
          cancelButtonText: '取消',
          inputValue: row.name,
          inputValidator: (v: string) => (v && v.trim() ? true : '名称不能为空'),
        }).catch(() => null)
        const newName = res?.value?.trim()
        if (!newName || newName === row.name) return
        try {
          await api.renamePath(row.path, newName, row.frn)
          ElMessage.success(`已重命名为：${newName}`)
          doSearch(props.query) // 刷新结果
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '删除（移入回收站）',
      danger: true,
      run: async () => {
        closeCtx()
        if (!row.path) {
          ElMessage.warning('该结果暂无完整路径（请先重建索引）')
          return
        }
        try {
          await ElMessageBox.confirm(`确定将「${row.name}」移入回收站？`, '删除确认', {
            confirmButtonText: '移入回收站',
            cancelButtonText: '取消',
            type: 'warning',
          })
        } catch {
          return
        }
        try {
          await api.deleteToTrash(row.path, row.frn, row.is_dir)
          ElMessage.success('已移入回收站：' + row.name)
          rows.value = rows.value.filter((r) => r.frn !== row.frn)
          total.value = Math.max(0, total.value - 1)
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
  ]
})
</script>

<style scoped>
.num-tab {
  font-variant-numeric: tabular-nums;
}
</style>
