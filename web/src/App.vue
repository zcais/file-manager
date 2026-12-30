<template>
  <el-container class="h-full">
    <!-- 顶栏：全局搜索 + 索引状态 -->
    <el-header height="52px" class="app-titlebar flex items-center gap-4">
      <div class="flex items-center gap-2 select-none">
        <!-- 品牌 logo（与任务栏/安装包图标同源：D 稿墨底） -->
        <img src="/logo.png" class="rounded-lg" width="30" height="30" alt="文件管理系统" />
        <span class="serif-title text-[18px]">文件管理系统</span>
        <!-- 侧栏收缩开关（批注#1：移至标题后面） -->
        <el-button data-zid="z69ngxi" :icon="collapsed ? Expand : Fold" text title="收起/展开侧栏" @click="collapsed = !collapsed" />
      </div>
      <el-input
        v-model="searchQuery"
        class="flex-1 max-w-[520px]"
        placeholder="全盘搜索：报告 2024 ext:pdf（支持多关键词 / 通配符 / size: dm: 语法）"
        clearable
        :prefix-icon="Search"
        @focus="switchTab('search')"
      />
      <div class="ml-auto flex items-center gap-3 text-xs opacity-80">
        <span class="flex items-center gap-1">
          <span class="inline-block w-2 h-2 rounded-full bg-[color:var(--paper)]"></span>
          USN 监听中
        </span>
        <span>索引 9,872,431 项 · 内存 612MB</span>
        <!-- 任务胶囊：跳转任务中心（原型批注#2 交互保持） -->
        <el-badge :value="2" :hidden="taskRunning === 0">
          <el-button :icon="DataLine" text @click="switchTab('tasks')">任务中心</el-button>
        </el-badge>
      </div>
    </el-header>

    <el-container class="flex-1 min-h-0">
      <!-- 左侧导航：视图切换 + 卷列表（可收缩）；右边界用素笺线色显式声明（批注#2） -->
      <el-aside :width="collapsed ? '52px' : '200px'" class="side-aside flex flex-col overflow-hidden">
        <el-menu
          :default-active="activeTab"
          :collapse="collapsed"
          :collapse-transition="false"
          class="border-r-0"
          @select="(k: string) => switchTab(k)"
        >
          <el-menu-item index="search" title="快速检索"><el-icon><Search /></el-icon><span>快速检索</span></el-menu-item>
          <el-menu-item index="browse" title="目录浏览"><el-icon><FolderOpened /></el-icon><span>目录浏览</span></el-menu-item>
          <el-menu-item index="versions" title="版本管理"><el-icon><Clock /></el-icon><span>版本管理</span></el-menu-item>
          <el-menu-item index="dedupe" title="重复清理"><el-icon><CopyDocument /></el-icon><span>重复清理</span></el-menu-item>
          <el-menu-item index="tasks" title="任务中心"><el-icon><DataLine /></el-icon><span>任务中心</span></el-menu-item>
          <el-menu-item index="space" title="空间分析"><el-icon><PieChart /></el-icon><span>空间分析</span></el-menu-item>
          <el-menu-item index="settings" title="设置"><el-icon><Setting /></el-icon><span>设置</span></el-menu-item>
        </el-menu>
        <div v-show="!collapsed" class="mt-auto p-3 vol-divider text-xs text-[color:var(--ink-2)]">
          <div class="font-medium text-gray-600 mb-2">已索引卷</div>
          <div v-for="v in volumes" :key="v.letter" class="flex items-center justify-between mb-1">
            <span>{{ v.letter }} {{ v.label }}</span>
            <el-tag size="small" :type="v.usnOk ? 'success' : 'warning'" effect="plain">
              {{ v.usnOk ? 'USN' : '重建' }}
            </el-tag>
          </div>
        </div>
      </el-aside>

      <!-- 主内容区：六大视图（S2 翻页式切换：Transition 包裹 + switching 锁） -->
      <el-main class="min-h-0 p-0 paper-bg">
        <Transition name="page" @after-leave="onPageLeft">
          <KeepAlive>
            <component :is="viewComponents[activeTab]" :key="activeTab" v-bind="viewProps[activeTab]" />
          </KeepAlive>
        </Transition>
      </el-main>

      <!-- 右侧：详情面板（仅检索/浏览视图显示——切换菜单即隐藏，批注#1；S5 纸签抽出） -->
      <DetailPanel
        v-if="selectedFile && (activeTab === 'search' || activeTab === 'browse')"
        class="paper-slide-in"
        :file="selectedFile"
        @close="selectedFile = null"
        @deleted="onFileDeleted"
      />
    </el-container>

    <!-- 底部状态栏 -->
    <el-footer height="26px" class="flex items-center gap-4 border-t border-gray-200 bg-white text-xs text-gray-500">
      <span>D:\\ 工作盘 · 索引实时</span>
      <span>上次全量扫描：2025-06-01 02:00（耗时 71s）</span>
      <span class="ml-auto">检索 P99：18ms · 原型数据为模拟</span>
    </el-footer>
  </el-container>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, computed, markRaw, type Component } from 'vue'
import { Search, FolderOpened, Clock, CopyDocument, DataLine, Setting, Fold, Expand, PieChart } from '@element-plus/icons-vue'
import SearchView from './views/SearchView.vue'
import BrowseView from './views/BrowseView.vue'
import VersionView from './views/VersionView.vue'
import DedupeView from './views/DedupeView.vue'
import TaskView from './views/TaskView.vue'
import SpaceView from './views/SpaceView.vue'
import SettingsView from './views/SettingsView.vue'
import DetailPanel from './components/DetailPanel.vue'
import { mockSearch, volumes, type FileHit } from './mock/data'

const activeTab = ref('search')
const collapsed = ref(false)
const searchQuery = ref('')
const taskRunning = ref(0)
const selectedFile = ref<FileHit | null>(null)

// ---------- S2 翻页式视图切换：动态组件 + switching 锁（防连点） ----------
const viewComponents = {
  search: markRaw(SearchView),
  browse: markRaw(BrowseView),
  versions: markRaw(VersionView),
  dedupe: markRaw(DedupeView),
  tasks: markRaw(TaskView),
  space: markRaw(SpaceView),
  settings: markRaw(SettingsView),
} as Record<string, Component>
const viewProps = computed(() => ({
  search: { query: searchQuery.value },
  browse: { onLocate: onLocateFile },
  versions: { onLocate: onLocateFile },
  dedupe: {},
  tasks: { onRunningChanged: (n: number) => (taskRunning.value = n) },
  settings: {},
}))
const switching = ref(false)
function switchTab(k: string) {
  if (switching.value || k === activeTab.value) return
  switching.value = true
  activeTab.value = k // leave 动画 180ms → onPageLeft 解锁
}

// ---------- 建库状态：App 级订阅（切页不丢事件），provide 给设置页展示 ----------
import { provide } from 'vue'
import { ElMessage as _ElMessage } from 'element-plus'
import { events as _events } from './api'
const buildState = ref<{ busy: boolean; done: string; count: number }>({
  busy: false,
  done: '',
  count: 0,
})
provide('buildState', buildState)
const _unsubs: (() => void)[] = []
// 逐个注册、单条失败不阻断其余（权限缺失/通道异常时至少不产生未处理 rejection）
async function wireEvent<T>(
  reg: (cb: (v: T) => void) => Promise<() => void>,
  cb: (v: T) => void,
) {
  try {
    _unsubs.push(await reg(cb))
  } catch (e) {
    console.error('[events] 监听注册失败：', e)
  }
}
onMounted(async () => {
  // 建库开始时补拉一次状态（应用可能在建库中途启动）
  await wireEvent(_events.onRebuildBusy, (b: boolean) => {
    buildState.value.busy = b
    if (b) {
      buildState.value.done = ''
      buildState.value.count = 0
    }
  })
  await wireEvent(_events.onRebuildProgress, (p: { count: number; message: string }) => {
    buildState.value.count = p.count
  })
  await wireEvent(
    _events.onRebuildDone,
    (d: { count: number; seconds: number; route: string }) => {
      buildState.value.busy = false
      buildState.value.count = d.count
      buildState.value.done = `建库完成：${d.count.toLocaleString()} 项 · ${d.seconds.toFixed(1)}s · 路线 ${d.route === 'mft' ? 'MFT 枚举' : '目录遍历'}`
      _ElMessage.success(`索引已就绪（${d.count.toLocaleString()} 项）`)
    },
  )
  await wireEvent(_events.onRebuildError, (msg: string) => {
    buildState.value.busy = false
    _ElMessage.error(String(msg))
  })
})
onBeforeUnmount(() => _unsubs.forEach((f) => f()))
function onPageLeft() {
  switching.value = false
}

function onLocateFile(f: FileHit) {
  selectedFile.value = f
  switchTab('search')
  searchQuery.value = f.name
  mockSearch(f.name)
}

function onSelectFile(e: Event) {
  selectedFile.value = (e as CustomEvent<FileHit>).detail
}

function onFileDeleted() {
  selectedFile.value = null
}

onMounted(() => document.addEventListener('prototype-select-file', onSelectFile))
onBeforeUnmount(() => document.removeEventListener('prototype-select-file', onSelectFile))
</script>
