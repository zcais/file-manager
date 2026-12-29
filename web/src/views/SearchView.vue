<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-auto">
    <!-- 过滤器条：模拟搜索语法快捷入口 -->
    <div class="flex items-center gap-2">
      <el-select v-model="extFilter" size="small" class="w-28" clearable placeholder="类型">
        <el-option v-for="e in ['docx', 'pdf', 'xlsx', 'html', '全部']" :key="e" :label="e" :value="e" />
      </el-select>
      <span class="ml-auto text-xs text-[color:var(--ink-3)]">命中 <b class="text-[color:var(--moss-600)]">{{ total }}</b> 项 · 显示前 {{ rows.length }}</span>
    </div>

    <!-- 结果表：命中数 + 行落纸/墨晕由全局 .el-table__row 动画接管 -->
    <el-table v-loading="loading" :data="rows" size="small" class="flex-1 search-table" highlight-current-row @row-click="onRow">
      <el-table-column label="文件名" min-width="300">
        <template #default="{ row }">
          <div class="flex items-center gap-2">
            <el-icon :size="16" :color="extColor(row.name)"><Document /></el-icon>
            <span class="text-ellipsis" v-html="highlight(row.name)"></span>
            <el-tag v-if="row.is_dir" size="small" effect="plain">目录</el-tag>
          </div>
        </template>
      </el-table-column>
      <el-table-column label="路径" min-width="360" show-overflow-tooltip>
        <template #default="{ row }">{{ row.path || `FRN ${row.frn}` }}</template>
      </el-table-column>
      <el-table-column label="FRN" width="120">
        <template #default="{ row }"><span class="num-tab">{{ row.frn }}</span></template>
      </el-table-column>
    </el-table>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { Document, Clock } from '@element-plus/icons-vue'
import { api, events, type FsChange, type Hit } from '../api'

const props = defineProps<{ query: string }>()
defineEmits<{ (e: 'go-versions'): void }>()

const extFilter = ref('')
const timeFilter = ref('')
const sizeFilter = ref('')
const pinyin = ref(true)

const rows = ref<Hit[]>([])
const total = ref(0)
const loading = ref(false)
let debounce: ReturnType<typeof setTimeout> | undefined
let unlisten: (() => void) | undefined

async function doSearch(q: string) {
  if (!q.trim()) { rows.value = []; total.value = 0; return }
  loading.value = true
  try {
    const hits = await api.search(q, 200)
    rows.value = hits
    total.value = hits.length
  } catch (e) {
    console.error('search failed', e)
  } finally {
    loading.value = false
  }
}

// 输入侧 query 由 App 顶栏传入；150ms debounce 后检索（S3 行落纸由全局动画接管）
watch(() => props.query, (q) => {
  clearTimeout(debounce)
  debounce = setTimeout(() => doSearch(q), 150)
}, { immediate: true })

// 实时变更：任何 Created/Renamed 命中当前关键词时刷新（低频防抖）
let unChanged: (() => void) | undefined
let refreshDebounce: ReturnType<typeof setTimeout> | undefined
onMounted(async () => {
  unChanged = await events.onChanged((changes: FsChange[]) => {
    const relevant = changes.some((c) => {
      const item = (c as Record<string, { name?: string }>)
      const inner = Object.values(item)[0]
      return typeof inner?.name === 'string' && inner.name.toLowerCase().includes(props.query.toLowerCase())
    })
    if (relevant) {
      clearTimeout(refreshDebounce)
      refreshDebounce = setTimeout(() => doSearch(props.query), 400)
    }
  })
})
onUnmounted(() => { unlisten?.(); unChanged?.(); clearTimeout(debounce) })

const extColor = (name: string) => {
  const e = name.split('.').pop()?.toLowerCase() || ''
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

const onRow = (row: Hit) => {
  document.dispatchEvent(new CustomEvent('prototype-select-file', { detail: { name: row.name, path: row.path || '', frn: row.frn } }))
}
</script>

<style scoped>
.num-tab {
  font-variant-numeric: tabular-nums;
}
</style>
