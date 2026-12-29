<template>
  <div class="h-full flex min-h-0">
    <!-- 目录树：数据从索引直出（不走文件系统 API，架构约束）；长名省略号截断+悬停全名（批注#5） -->
    <div class="w-64 shrink-0 border-r border-gray-200 bg-white overflow-auto p-2">
      <el-tree :data="tree" :props="{ label: 'label', children: 'children' }" default-expand-all @node-click="onNode" />
    </div>

    <div class="flex-1 flex flex-col min-w-0 p-4 gap-3">
      <!-- 面包屑动态层级可点回跳 + 复制/粘贴路径（批注#2） -->
      <div class="flex items-center gap-2 min-w-0">
        <el-breadcrumb separator="/" class="min-w-0">
          <el-breadcrumb-item v-for="(seg, i) in crumbSegments" :key="i">
            <span class="cursor-pointer hover:text-blue-500" @click="goToLevel(i)">{{ seg }}</span>
          </el-breadcrumb-item>
        </el-breadcrumb>
        <div class="ml-auto flex items-center gap-2 shrink-0">
          <el-input
            v-model="pathInput"
            size="small"
            placeholder="粘贴路径，如 D:\工作\产品"
            class="!w-56"
            clearable
            @keyup.enter="openPath"
          />
          <el-button size="small" @click="openPath">打开</el-button>
          <el-button size="small" :icon="DocumentCopy" title="复制当前目录路径" @click="copyCurrentPath">复制路径</el-button>
        </div>
      </div>

      <div class="flex items-center gap-2">
        <span class="text-xs text-gray-500">{{ itemCount }} · 按索引直出，浏览响应目标 &lt;100ms · 表头点击排序</span>
        <el-checkbox v-model="showHidden" size="small" class="ml-auto">显示隐藏文件</el-checkbox>
      </div>

      <!-- 表头真实排序（批注#3，EP 内部排序直接接管）；行右键唤出菜单（批注#4） -->
      <el-table :data="rows" size="small" class="flex-1" @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
        <el-table-column label="名称" min-width="300" sortable :sort-method="byName">
          <template #default="{ row }">
            <div class="flex items-center gap-2 min-w-0">
              <el-icon :size="16" :color="row.kind === 'folder' ? '#e6a23c' : '#2b7cd9'" class="shrink-0">
                <FolderOpened v-if="row.kind === 'folder'" />
                <Document v-else />
              </el-icon>
              <span class="truncate" :title="row.label">{{ row.label }}</span>
            </div>
          </template>
        </el-table-column>
        <el-table-column label="大小" width="110" sortable :sort-method="bySize">
          <template #default="{ row }">{{ row.size ?? '—' }}</template>
        </el-table-column>
        <el-table-column label="包含项" width="90" sortable :sort-method="byItems">
          <template #default="{ row }">{{ row.items ?? '—' }}</template>
        </el-table-column>
        <el-table-column prop="time" label="修改时间" width="150" sortable :sort-method="byTime" />
        <template #empty>该目录为 mock 占位（完整数据见 D:\工作\产品）</template>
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
import { browseChildren, type BrowseNode } from '../mock/data'
import type { FileHit } from '../mock/data'

const showHidden = ref(false)
const pathInput = ref('')
const ctx = ref<{ x: number; y: number; row: BrowseNode } | null>(null)

/* ---------- 目录树（含超长名验证节点） ---------- */
const tree = [
  {
    label: 'D:\\ 工作盘',
    children: [
      {
        label: '工作',
        children: [{ label: '产品' }, { label: '市场' }, { label: '测试' }, { label: '人事' }]
      },
      {
        label: 'VM',
        children: [{ label: 'win11-dev.vhdx' }, { label: '2025Q2-产品线-市场推广与品牌合作专项-会议纪要与行动项清单-终稿v3(合并审阅定稿版).docx' }]
      },
      { label: '下载' }
    ]
  },
  {
    label: 'C:\\ 系统',
    children: [{ label: 'Users' }, { label: 'Windows（已排除）', disabled: true }]
  },
  {
    label: 'E:\\ 资料盘',
    children: [{ label: '备份' }, { label: '虚拟机备份' }]
  }
]

/* ---------- 路径与面包屑（动态） ---------- */
const KNOWN_DIRS = ['工作', '产品', '市场', '测试', '人事', '下载', 'VM', 'Users', '备份', '虚拟机备份']
const segments = ref<string[]>(['工作', '产品'])
const crumbSegments = computed(() => ['D:\\', ...segments.value])

function goToLevel(i: number) {
  segments.value = i === 0 ? [] : segments.value.slice(0, i)
}

const TREE_PATH: Record<string, string[]> = {
  工作: ['工作'],
  产品: ['工作', '产品'],
  市场: ['工作', '市场'],
  测试: ['工作', '测试'],
  人事: ['工作', '人事'],
  下载: ['下载'],
  VM: ['VM'],
  Users: ['Users'],
  备份: ['备份'],
  虚拟机备份: ['备份', '虚拟机备份']
}

function onNode(n: { label: string }) {
  const p = TREE_PATH[n.label]
  if (p) segments.value = p
}

function currentPath(): string {
  return 'D:\\' + segments.value.join('\\')
}

function copyCurrentPath() {
  navigator.clipboard
    ?.writeText(currentPath())
    .then(() => ElMessage.success('已复制：' + currentPath()))
    .catch(() => ElMessage.warning('复制失败（浏览器剪贴板权限受限，原型环境属正常）'))
}

function openPath() {
  const p = pathInput.value.trim()
  if (!p) return
  const norm = p.replace(/\//g, '\\')
  const segs = norm.split('\\').filter(Boolean)
  // 卷根：D:\ 或 D:
  if (segs.length === 1 && /^[a-zA-Z]:$/.test(segs[0])) {
    segments.value = []
    ElMessage.success('已打开卷根目录：' + segs[0].toUpperCase() + '\\')
    return
  }
  const body = segs[0].endsWith(':') ? segs.slice(1) : segs
  const known = body.length > 0 && body.every((s) => KNOWN_DIRS.includes(s))
  if (known) {
    segments.value = body
    ElMessage.success('已打开：D:\\' + body.join('\\'))
  } else {
    ElMessage.error('路径不存在或不在已索引范围（原型仅内置 D:\\ 部分目录）')
  }
}

/* ---------- 目录内容 + 表头排序 ---------- */
const rows = computed<BrowseNode[]>(() => (segments.value.join('\\') === '工作\\产品' ? browseChildren : []))
const itemCount = computed(() => `${rows.value.length} 项`)

const byName = (a: BrowseNode, b: BrowseNode) => a.label.localeCompare(b.label, 'zh')
const byTime = (a: BrowseNode, b: BrowseNode) => a.time.localeCompare(b.time)
const byItems = (a: BrowseNode, b: BrowseNode) => (a.items ?? -1) - (b.items ?? -1)
function sizeToMB(s?: string): number {
  if (!s) return -1
  const m = s.match(/([\d.]+)\s*(B|KB|MB|GB)/i)
  if (!m) return -1
  const v = parseFloat(m[1])
  const u = m[2].toUpperCase()
  return u === 'GB' ? v * 1024 : u === 'MB' ? v : u === 'KB' ? v / 1024 : v / 1048576
}
const bySize = (a: BrowseNode, b: BrowseNode) => sizeToMB(a.size) - sizeToMB(b.size)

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

function toFileHit(row: BrowseNode): FileHit {
  return {
    frn: '5C6D-8E21',
    name: row.label,
    path: currentPath() + '\\' + row.label,
    ext: (row.label.split('.').pop() || '').toLowerCase(),
    sizeMB: sizeToMB(row.size) || 4.2,
    mtime: row.time,
    links: 1
  }
}
function dispatchSelect(f: FileHit) {
  document.dispatchEvent(new CustomEvent('prototype-select-file', { detail: f }))
}

const ctxMenuItems = computed(() => {
  const row = ctx.value?.row
  if (!row) return []
  const isFile = row.kind === 'file'
  return [
    {
      label: isFile ? '打开' : '进入',
      danger: false,
      run: () => {
        closeCtx()
        if (isFile) ElMessage.success(`已调用系统默认程序打开：${row.label}（mock）`)
        else onNode({ label: row.label })
      }
    },
    {
      label: '打开所在目录',
      danger: false,
      run: () => {
        closeCtx()
        ElMessage.info(`所在目录：${currentPath()}（已在浏览视图内）`)
      }
    },
    {
      label: '复制路径',
      danger: false,
      run: () => {
        closeCtx()
        const full = currentPath() + '\\' + row.label
        navigator.clipboard?.writeText(full).then(() => ElMessage.success('已复制：' + full)).catch(() => {})
      }
    },
    {
      label: '检索定位',
      danger: false,
      run: () => {
        closeCtx()
        if (isFile) dispatchSelect(toFileHit(row))
        else ElMessage.info('目录请在左侧树中导航（mock）')
      }
    },
    {
      label: '删除（移入回收站）',
      danger: true,
      run: () => {
        closeCtx()
        ElMessage.warning(`已移入回收站：${row.label}（mock：真实实现走回收站 API，可恢复）`)
      }
    },
    {
      label: '属性',
      danger: false,
      run: () => {
        closeCtx()
        if (isFile) dispatchSelect(toFileHit(row))
        else ElMessage.info(`${row.label}：${row.items ?? '—'} 项（目录属性面板开发中）`)
      }
    }
  ]
})

/* ---------- 行点击：打开详情 ---------- */
function onRow(row: BrowseNode) {
  if (row.kind === 'file') dispatchSelect(toFileHit(row))
}
</script>

<style scoped>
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

