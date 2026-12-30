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
            <span class="crumb-seg" :class="{ cur: !segments.length }" :title="volumeRoot" @click.stop="goToRoot">{{ volumeRoot.replace(':', '') }}</span>
            <span class="crumb-arrow" title="展开此层下的文件夹" @click.stop="openCrumbMenu(-1, $event)">›</span>
            <template v-for="(seg, i) in segments" :key="seg.frn">
              <span
                class="crumb-seg"
                :class="{ cur: i === segments.length - 1 }"
                :title="currentPathTo(i)"
                @click.stop="goToLevel(i)"
              >{{ seg.label }}</span>
              <span
                class="crumb-arrow"
                title="展开此层下的文件夹"
                @click.stop="openCrumbMenu(i, $event)"
              >›</span>
            </template>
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

      <!-- 面包屑下拉：某层 › 的同级子文件夹列表 -->
      <teleport to="body">
        <div
          v-if="crumbMenu"
          class="crumb-menu fixed z-[3000] min-w-[200px] max-h-[320px] overflow-auto rounded-md border bg-white shadow-lg py-1 text-sm select-none"
          :style="{ left: crumbMenu.x + 'px', top: crumbMenu.y + 'px' }"
          @click.stop
        >
          <div
            v-for="c in crumbMenu.items"
            :key="c.frn"
            class="px-3 py-1.5 hover:bg-gray-100 cursor-pointer flex items-center gap-2 truncate"
            @click.stop="jumpToCrumb(c)"
          >
            <el-icon :size="14" color="#e6a23c"><FolderOpened /></el-icon>
            <span class="truncate">{{ c.label }}</span>
            <span v-if="c.items != null" class="ml-auto text-xs text-gray-400 num-tab shrink-0">{{ c.items }}</span>
          </div>
          <div v-if="!crumbMenu.items.length" class="px-3 py-2 text-xs text-gray-400">无子文件夹</div>
        </div>
      </teleport>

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
import { ElMessage, ElMessageBox } from 'element-plus'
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
const currentFrn = ref('0:0') // '0:0' = 默认卷（D:）卷根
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
// 多卷：卷根 frn = "vol:0"（vol_id 由后端注册表分配：D:=0、C:=1、E:=2 依启动顺序）
const tree = ref<TreeNode[]>([
  { label: 'C:（系统）', frn: '1:0', path: 'C:\\', leaf: false },
  { label: 'D:（工作盘）', frn: '0:0', path: 'D:\\', leaf: false },
  { label: 'E:（资料盘）', frn: '2:0', path: 'E:\\', leaf: false },
])

function loadTreeNode(node: TreeNode, resolve: (children: TreeNode[]) => void) {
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
    .catch(() => {
      // 未注册/未建库的卷：静默空态（设置页可看各卷状态）
      resolve([])
    })
}

function onTreeNode(node: TreeNode) {
  currentFrn.value = node.frn
  if (node.frn.endsWith(':0')) {
    segments.value = []
  } else {
    // 用完整路径回溯整链（与 openPath 一致）：否则面包屑只剩叶级，D:\docs 会显示成 D:\
    api
      .resolvePathChain(node.path.replace(/\\+$/, ''))
      .then((chain) => {
        segments.value = chain
          .filter((c) => c.frn !== '0')
          .map((c) => ({ frn: c.frn, label: c.name }))
      })
      .catch(() => {
        // 链解析失败（路径未入索引等）：退回「卷根 + 叶」两级
        segments.value = [{ frn: node.frn, label: node.label }]
      })
  }
  volumeRoot.value = node.path.split('\\')[0]
  pathInput.value = node.path
  loadChildren()
}

/* ---------- 面包屑：FRN 链动态回溯 + › 下拉同级文件夹 ---------- */
const segments = ref<{ frn: string; label: string }[]>([])

function goToRoot() {
  crumbMenu.value = null
  segments.value = []
  currentFrn.value = volumeRoot.value.startsWith('C') ? '1:0' : volumeRoot.value.startsWith('E') ? '2:0' : '0:0'
  pathInput.value = volumeRoot.value + '\\'
  loadChildren()
}

function goToLevel(i: number) {
  crumbMenu.value = null
  segments.value = segments.value.slice(0, i + 1)
  currentFrn.value = segments.value[segments.value.length - 1].frn
  pathInput.value = currentPath()
  loadChildren()
}

function currentPathTo(i: number): string {
  return volumeRoot.value + '\\' + segments.value.slice(0, i + 1).map((s) => s.label).join('\\')
}

/* › 下拉：列出该层下的子文件夹（= 下一段的同级选项），点击即跳 */
const crumbMenu = ref<{ level: number; x: number; y: number; items: BrowseNode[] } | null>(null)

async function openCrumbMenu(i: number, e: MouseEvent) {
  if (crumbMenu.value?.level === i) {
    crumbMenu.value = null
    return
  }
  // i = -1 表示卷根（segments 为空时）：子文件夹即卷根直接子项
  const parentFrn = i < 0 ? (volumeRoot.value.startsWith('C') ? '1:0' : volumeRoot.value.startsWith('E') ? '2:0' : '0:0') : segments.value[i].frn
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  crumbMenu.value = { level: i, x: rect.left, y: rect.bottom + 4, items: [] } // 先出壳，数据到了填充
  try {
    const items = (await api.listChildren(parentFrn))
      .filter((r) => r.is_dir)
      .map(mapRow)
    if (crumbMenu.value?.level === i) crumbMenu.value.items = items
  } catch {
    if (crumbMenu.value?.level === i) crumbMenu.value.items = []
  }
}

function jumpToCrumb(c: BrowseNode) {
  const level = crumbMenu.value?.level
  crumbMenu.value = null
  if (level == null) return
  segments.value = [...segments.value.slice(0, Math.max(level, 0)), { frn: c.frn, label: c.label }]
  currentFrn.value = c.frn
  pathInput.value = currentPath()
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
    // 卷根（frn 以 ':0' 结尾）清空链；否则整链填充（含每一级，面包屑完整可回跳）
    segments.value = chain.filter((c) => !c.frn.endsWith(':0')).map((c) => ({ frn: c.frn, label: c.name }))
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
  ctx.value = { x: Math.min(e.clientX, window.innerWidth - 190), y: Math.min(e.clientY, window.innerHeight - 280), row }
}
function closeCtx() {
  ctx.value = null
  crumbMenu.value = null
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
  const fullPath = currentPath() + '\\' + row.label
  return [
    {
      label: row.isDir ? '进入' : '打开',
      danger: false,
      run: async () => {
        closeCtx()
        if (row.isDir) {
          enterDir(row)
          return
        }
        try {
          await api.openPath(fullPath)
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '在资源管理器中显示',
      danger: false,
      run: async () => {
        closeCtx()
        try {
          await api.revealInExplorer(fullPath)
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '复制名称',
      danger: false,
      run: () => {
        closeCtx()
        navigator.clipboard?.writeText(row.label).then(() => ElMessage.success('已复制：' + row.label)).catch(() => {})
      },
    },
    {
      label: '复制完整路径',
      danger: false,
      run: () => {
        closeCtx()
        navigator.clipboard?.writeText(fullPath).then(() => ElMessage.success('已复制：' + fullPath)).catch(() => {})
      },
    },
    {
      label: '重命名',
      danger: false,
      run: async () => {
        closeCtx()
        const res = await ElMessageBox.prompt('输入新名称', `重命名：${row.label}`, {
          confirmButtonText: '重命名',
          cancelButtonText: '取消',
          inputValue: row.label,
          inputValidator: (v: string) => (v && v.trim() ? true : '名称不能为空'),
        }).catch(() => null)
        const newName = res?.value?.trim()
        if (!newName || newName === row.label) return
        try {
          await api.renamePath(fullPath, newName, row.frn)
          ElMessage.success(`已重命名为：${newName}`)
          // 本地即时更新（不等重新拉取）
          row.label = newName
          await loadChildren()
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
        try {
          await ElMessageBox.confirm(`确定将「${row.label}」移入回收站？`, '删除确认', {
            confirmButtonText: '移入回收站',
            cancelButtonText: '取消',
            type: 'warning',
          })
        } catch {
          return
        }
        try {
          await api.deleteToTrash(fullPath, row.frn, row.isDir)
          ElMessage.success('已移入回收站：' + row.label)
          // 本地即时移除（不等 USN 回流）
          rows.value = rows.value.filter((r) => r.frn !== row.frn)
          await loadChildren()
        } catch (e) {
          ElMessage.error(String(e))
        }
      },
    },
    {
      label: '属性',
      danger: false,
      run: () => {
        closeCtx()
        const detail = row.isDir
          ? `类型：文件夹\n直接子项：${row.items ?? '?'}\n修改时间：${fmtTime(row.mtime)}\n路径：${fullPath}`
          : `类型：文件\n大小：${fmtSize(row.size)}\n修改时间：${fmtTime(row.mtime)}\n路径：${fullPath}`
        ElMessageBox.alert(detail, row.label, { confirmButtonText: '关闭' }).catch(() => {})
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
  padding: 2px 4px;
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
/* 面包屑分隔符 ›：可点下拉该层子文件夹 */
.crumb-arrow {
  padding: 2px 2px;
  border-radius: 4px;
  cursor: pointer;
  color: var(--ink-3, #909399);
  font-size: 12px;
  line-height: 1;
  flex-shrink: 0;
  user-select: none;
}
.crumb-arrow:hover {
  background: var(--moss-50, #f4f6f2);
  color: var(--moss-700, #55664a);
}
/* 面包屑下拉菜单：同右键菜单纸白风格 */
.crumb-menu {
  background: var(--panel, #fff);
  border-color: var(--line, #e4e7ed);
  box-shadow: var(--sh-2, 0 4px 12px rgba(0, 0, 0, 0.08));
  border-radius: var(--r-md, 6px);
  color: var(--ink-2, #606266);
}
/* 面包屑当前级：苔绿 */
:deep(.el-breadcrumb__inner .cur-seg) {
  color: var(--moss-600);
}
</style>
