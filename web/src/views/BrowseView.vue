<template>
  <div class="h-full flex min-h-0">
    <!-- 目录树：盘符 + 索引直出懒加载 -->
    <div class="w-64 shrink-0 border-r border-gray-200 bg-white overflow-auto p-2">
      <el-tree
        :data="tree"
        :props="{ label: 'label', children: 'children', isLeaf: 'leaf' }"
        lazy
        :load="loadTreeNode"
        @node-click="onTreeNode"
      />
    </div>

    <div class="flex-1 flex flex-col min-w-0 p-4 gap-3">
      <!-- 资源管理器式路径条：段可点（跳任意级）；右侧按钮切编辑模式粘贴/输入完整路径 -->
      <div class="flex items-center gap-2 min-w-0">
        <div class="flex-1 min-w-0 path-bar" @click="startEdit">
          <template v-if="!editing">
            <span class="crumb-seg" :class="{ cur: i === crumbSegments.length - 1 }" v-for="(seg, i) in crumbSegments" :key="i" @click.stop="goToLevel(i)">{{ seg }}</span>
          </template>
          <input
            v-else
            ref="pathEditEl"
            v-model="pathInput"
            class="path-edit"
            spellcheck="false"
            placeholder="输入完整路径，如 D:\文件管理系统\web"
            @keyup.enter="openPath"
            @keyup.esc="editing = false"
            @blur="editing = false"
          />
        </div>
        <el-button size="small" :icon="DocumentCopy" title="复制当前目录路径" @click="copyCurrentPath">复制路径</el-button>
      </div>

      <div class="flex items-center gap-2">
        <span class="text-xs text-gray-500">{{ itemCount }} · 按索引直出 · 表头点击排序</span>
        <el-checkbox v-model="showHidden" size="small" class="ml-auto">显示隐藏文件</el-checkbox>
      </div>

      <el-table v-loading="loading" :data="filteredRows" size="small" class="flex-1" @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
        <el-table-column label="名称" min-width="300" sortable :sort-method="byName">
          <template #default="{ row }">
            <div class="flex items-center gap-2 min-w-0">
              <el-icon :size="16" :color="row.isDir ? '#e6a23c' : '#2b7cd9'" class="shrink-0">
                <FolderOpened v-if="row.isDir" />
                <Document v-else />
              </el-icon>
              <span class="truncate" :title="row.label">{{ row.label }}</span>
            </div>
          </template>
        </el-table-column>
        <el-table-column label="大小" width="110" sortable :sort-method="bySize">
          <template #default="{ row }">
            <span v-if="row.isDir" class="text-gray-400">—</span>
            <span v-else class="num-tab">{{ fmtSize(row.size) }}</span>
          </template>
        </el-table-column>
        <el-table-column label="包含项" width="90" sortable :sort-method="byItems">
          <template #default="{ row }">
            <span v-if="row.items != null" class="num-tab">{{ row.items }}</span>
            <span v-else class="text-gray-400">—</span>
          </template>
        </el-table-column>
        <el-table-column label="修改时间" width="160" sortable :sort-method="byTime">
          <template #default="{ row }">
            <span class="num-tab">{{ fmtTime(row.mtime) }}</span>
          </template>
        </el-table-column>
        <template #empty>此目录为空（或尚未建库）</template>
      </el-table>
    </div>

    <!-- 右键菜单：teleport 到 body + fixed，不被滚动容器裁切 -->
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
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Document, DocumentCopy, FolderOpened } from '@element-plus/icons-vue'
import { api, type ChildRow } from '../api'

const showHidden = ref(false)
const pathInput = ref('')
const ctx = ref<{ x: number; y: number; row: BrowseNode } | null>(null)
/* 资源管理器式路径条：默认展示可点分段，点击切编辑模式 */
const editing = ref(false)
const pathEditEl = ref<HTMLInputElement | null>(null)
function startEdit() {
  pathInput.value = currentPath()
  editing.value = true
  requestAnimationFrame(() => {
    pathEditEl.value?.focus()
    pathEditEl.value?.select()
  })
}

type BrowseNode = {
  frn: string // >2^53，字符串承载
  parent: string
  label: string
  isDir: boolean
  size: number
  mtime: number
  items?: number | null // 目录直接子项数（后端聚合）
}

/* ---------- 卷与目录导航 ---------- */
const currentFrn = ref('0') // '0' = 卷根
const volumeRoot = ref('D:')
const rows = ref<BrowseNode[]>([])
const loading = ref(false)

function mapRow(r: ChildRow): BrowseNode {
  return {
    frn: r.frn,
    parent: r.parent,
    label: r.name,
    isDir: r.is_dir,
    size: r.size,
    mtime: r.mtime,
    items: r.items, // 后端聚合（相关子查询），无 N+1
  }
}

async function loadChildren() {
  loading.value = true
  try {
    const list = await api.listChildren(currentFrn.value)
    rows.value = list.map(mapRow)
  } catch (e) {
    rows.value = []
    ElMessage.error(String(e))
  } finally {
    loading.value = false
  }
}
onMounted(loadChildren)

const filteredRows = computed(() =>
  showHidden.value ? rows.value : rows.value.filter((r) => !r.label.startsWith('.')),
)

const itemCount = computed(() => `${filteredRows.value.length} 项`)

/* ---------- 目录树：盘符节点 + 懒加载子目录 ---------- */
type TreeNode = { label: string; frn: string; path: string; leaf?: boolean; children?: TreeNode[] }
const tree = ref<TreeNode[]>([
  { label: 'C:（系统）', frn: '-1', path: 'C:\\', leaf: false },
  { label: 'D:（工作盘）', frn: '0', path: 'D:\\', leaf: false },
  { label: 'E:（资料盘）', frn: '-1', path: 'E:\\', leaf: false },
])

function loadTreeNode(node: TreeNode, resolve: (children: TreeNode[]) => void) {
  // 仅当前索引卷（D:）有数据；其余盘符提示未索引
  if (node.frn === '-1') {
    ElMessage.info(`${node.label} 未建索引（当前仅 D: 卷已索引）`)
    resolve([])
    return
  }
  api
    .listChildren(node.frn)
    .then((list) =>
      resolve(
        list
          .filter((r) => r.is_dir)
          .map((r) => ({
            label: r.name,
            frn: r.frn,
            path: node.path + r.name + '\\',
            leaf: false,
          })),
      ),
    )
    .catch(() => resolve([]))
}

function onTreeNode(node: TreeNode) {
  if (node.frn === '-1') return
  currentFrn.value = node.frn
  if (node.frn === '0') {
    segments.value = []
  } else {
    // 面包屑整链重建代价高，先以「卷根 + 叶」两级呈现；层级随导航自然生长
    segments.value = [{ frn: node.frn, label: node.label }]
  }
  volumeRoot.value = node.path.split('\\')[0]
  pathInput.value = node.path
  loadChildren()
}

/* ---------- 面包屑：FRN 链动态回溯 ---------- */
const segments = ref<{ frn: string; label: string }[]>([])
const crumbSegments = computed(() => [volumeRoot.value + '\\', ...segments.value.map((s) => s.label)])

function goToLevel(i: number) {
  if (i === 0) {
    currentFrn.value = 0
    segments.value = []
  } else {
    segments.value = segments.value.slice(0, i)
    currentFrn.value = segments.value[segments.value.length - 1].frn
  }
  loadChildren()
}

function enterDir(node: BrowseNode) {
  currentFrn.value = node.frn
  segments.value = [...segments.value, { frn: node.frn, label: node.label }]
  pathInput.value = currentPath()
  loadChildren()
}

function currentPath(): string {
  return volumeRoot.value + '\\' + segments.value.map((s) => s.label).join('\\')
}

function copyCurrentPath() {
  navigator.clipboard
    ?.writeText(currentPath())
    .then(() => ElMessage.success('已复制：' + currentPath()))
    .catch(() => ElMessage.warning('复制失败（剪贴板权限受限）'))
}

async function openPath() {
  const p = pathInput.value.trim()
  if (!p) return
  editing.value = false
  try {
    // 逐级解析（frn_by_path 单段即可判定），拿到整链 FRN 后一次导航到位
    const chain = await api.resolvePathChain(p)
    if (!chain.length) {
      ElMessage.warning('路径不在索引中：' + p)
      return
    }
    const last = chain[chain.length - 1]
    currentFrn.value = last.frn
    // 卷根（frn='0'）清空链；否则整链填充（含每一级，面包屑完整可回跳）
    segments.value = chain.filter((c) => c.frn !== '0').map((c) => ({ frn: c.frn, label: c.name }))
    volumeRoot.value = (p.split(/[\\/]/)[0] || 'D:').toUpperCase()
    pathInput.value = currentPath()
    await loadChildren()
  } catch (e) {
    ElMessage.warning(String(e))
  }
}

/* ---------- 排序与格式化 ---------- */
const byName = (a: BrowseNode, b: BrowseNode) => a.label.localeCompare(b.label, 'zh')
const byTime = (a: BrowseNode, b: BrowseNode) => a.mtime - b.mtime
const byItems = (a: BrowseNode, b: BrowseNode) => (a.items ?? -1) - (b.items ?? -1)
const bySize = (a: BrowseNode, b: BrowseNode) => a.size - b.size

function fmtSize(bytes: number): string {
  if (!bytes) return '0 B'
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

/* ---------- 右键菜单 ---------- */
function onRowCtx(row: BrowseNode, _col: unknown, e: MouseEvent) {
  e.preventDefault()
  ctx.value = { x: Math.min(e.clientX, window.innerWidth - 190), y: Math.min(e.clientY, window.innerHeight - 220), row }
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
onBeforeUnmount(() => {
  window.removeEventListener('click', closeCtx)
  window.removeEventListener('contextmenu', onWinCtx)
  window.removeEventListener('keydown', onKey)
})

const ctxMenuItems = computed(() => {
  const row = ctx.value?.row
  if (!row) return []
  return [
    {
      label: row.isDir ? '进入' : '打开',
      danger: false,
      run: () => {
        closeCtx()
        if (row.isDir) enterDir(row)
        else ElMessage.info(`打开文件：${row.label}（系统默认程序打开为 M2 功能）`)
      },
    },
    {
      label: '打开所在目录',
      danger: false,
      run: () => {
        closeCtx()
        ElMessage.info(`所在目录：${currentPath()}`)
      },
    },
    {
      label: '复制路径',
      danger: false,
      run: () => {
        closeCtx()
        const full = currentPath() + '\\' + row.label
        navigator.clipboard?.writeText(full).then(() => ElMessage.success('已复制：' + full)).catch(() => {})
      },
    },
    {
      label: '属性',
      danger: false,
      run: () => {
        closeCtx()
        const detail = row.isDir
          ? `${row.label}：${row.items ?? '?'} 个直接子项`
          : `${row.label}：${fmtSize(row.size)} · ${fmtTime(row.mtime)}`
        ElMessage.info(detail)
      },
    },
    {
      label: '删除（移入回收站）',
      danger: true,
      run: () => {
        closeCtx()
        ElMessage.warning(`删除功能将在 M2 接入回收站 API（当前不执行任何删除）`)
      },
    },
  ]
})

/* ---------- 行点击：目录进入 / 文件详情（占位） ---------- */
function onRow(row: BrowseNode) {
  if (row.isDir) enterDir(row)
}
</script>

<style scoped>
.num-tab {
  font-variant-numeric: tabular-nums;
}
/* 资源管理器式路径条 */
.path-bar {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 28px;
  padding: 0 8px;
  border: 1px solid var(--line, #e4e7ed);
  border-radius: 6px;
  background: #fff;
  cursor: text;
  overflow: hidden;
  min-width: 0;
}
.crumb-seg {
  padding: 2px 8px;
  border-radius: 4px;
  cursor: pointer;
  white-space: nowrap;
  color: var(--ink-2, #606266);
  font-size: 13px;
  flex-shrink: 0;
}
.crumb-seg:hover {
  background: var(--moss-50, #f4f6f2);
  color: var(--moss-700, #55664a);
}
.crumb-seg.cur {
  color: var(--moss-600, #6e7a62);
  font-weight: 600;
}
.path-edit {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  font-size: 13px;
  background: transparent;
  color: var(--ink-2, #303133);
}
/* 素笺对齐：右键菜单纸白 + 苔绿 hover（danger 赭红系） */
.ctx-menu {
  background: var(--panel);
  border-color: var(--line);
  box-shadow: var(--sh-2);
  border-radius: var(--r-md);
  color: var(--ink-2);
}
.ctx-menu > div:hover {
  background: var(--moss-50);
  color: var(--moss-700);
}
.ctx-menu > div.danger {
  color: var(--dgr);
}
.ctx-menu > div.danger:hover {
  background: #f7e9e4;
  color: var(--dgr-700);
}
/* 面包屑当前级：苔绿 */
:deep(.el-breadcrumb__inner .cur-seg) {
  color: var(--moss-600);
}
</style>
