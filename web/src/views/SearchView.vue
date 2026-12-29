<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-auto">
    <!-- 过滤器条：类型过滤真实生效（前端对已返回结果过滤） -->
    <div class="flex items-center gap-2">
      <el-select v-model="extFilter" size="small" class="w-28" clearable placeholder="类型">
        <el-option v-for="e in ['docx', 'pdf', 'xlsx', 'html', '全部']" :key="e" :label="e" :value="e" />
      </el-select>
      <span class="ml-auto text-xs text-[color:var(--ink-3)]">
        命中 <b class="text-[color:var(--moss-600)]">{{ total }}</b> 项
        <template v-if="extFilter && extFilter !== '全部'"> · 类型 {{ extFilter }}：{{ filteredRows.length }}</template>
      </span>
    </div>

    <!-- 结果表：文件名/路径/大小/类型/修改时间（FRN 为内部标识不再占用列） -->
    <el-table v-loading="loading" :data="filteredRows" size="small" class="flex-1 search-table" highlight-current-row @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
      <el-table-column label="文件名" min-width="280" sortable :sort-method="byName">
        <template #default="{ row }">
          <div class="flex items-center gap-2">
            <el-icon :size="16" :color="row.is_dir ? '#e6a23c' : extColor(row.name)">
              <FolderOpened v-if="row.is_dir" />
              <Document v-else />
            </el-icon>
            <span class="text-ellipsis" v-html="highlight(row.name)"></span>
            <el-tag v-if="row.is_dir" size="small" effect="plain">目录</el-tag>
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
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { ElMessage } from 'element-plus'
import { Document, FolderOpened } from '@element-plus/icons-vue'
import { api, events, type FsChange, type Hit } from '../api'

const props = defineProps<{ query: string }>()

const extFilter = ref('')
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

// 类型过滤：目录（无扩展名概念）始终保留；文件按扩展名匹配
const filteredRows = computed(() => {
  if (!extFilter.value || extFilter.value === '全部') return rows.value
  const e = extFilter.value.toLowerCase()
  return rows.value.filter((r) => r.is_dir || extOf(r.name) === e)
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

/* 右键：复制路径 */
const ctx = ref<{ x: number; y: number; row: Hit } | null>(null)
function onRowCtx(row: Hit, _c: unknown, e: MouseEvent) {
  e.preventDefault()
  ctx.value = { x: e.clientX, y: e.clientY, row }
}
function closeCtx() {
  ctx.value = null
}
function copyRowPath() {
  const r = ctx.value?.row
  closeCtx()
  if (!r?.path) return
  navigator.clipboard?.writeText(r.path).then(() => ElMessage.success('已复制：' + r.path)).catch(() => {})
}
</script>

<style scoped>
.num-tab {
  font-variant-numeric: tabular-nums;
}
</style>
