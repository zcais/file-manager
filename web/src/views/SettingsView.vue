<template>
  <div data-zid="z509649" class="h-full p-6 overflow-auto max-w-[930px] mx-auto">
    <h3 class="text-[15px] font-semibold mb-4">设置</h3>

    <el-card shadow="never" class="mb-4">
      <template #header><span class="serif-title text-[14px]">索引与监控<span class="fr-tag">FR-01 / 03 / 16</span></span></template>
      <div class="space-y-4">
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">全量建库</span>
          <el-button type="primary" size="small" :loading="buildState.busy" @click="rebuild">开始建库</el-button>
          <span v-if="buildState.busy" class="text-xs text-[color:var(--moss-600)] num-tab">{{ buildState.count.toLocaleString() }} 项</span>
        </div>
        <div v-if="buildState.done" class="text-xs text-[color:var(--ink-3)] num-tab">{{ buildState.done }}</div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">监控卷</span>
          <el-checkbox-group v-model="vols">
            <el-checkbox value="C" label="C: 系统" />
            <el-checkbox value="D" label="D: 工作盘" />
            <el-checkbox value="E" label="E: 资料盘" />
          </el-checkbox-group>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">关闭时最小化到托盘</span>
          <el-switch v-model="tray" />
          <span class="text-xs text-gray-400">保持 USN 游标连续，避免重启补扫</span>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">排除目录</span>
          <div class="flex flex-wrap gap-1 items-center">
            <el-tag v-for="r in excludes" :key="r" closable size="small" @close="removeExclude(r)">{{ r }}</el-tag>
            <el-input v-model="newRule" size="small" class="!w-40" placeholder="目录 D:\VM 或 *.tmp" @keyup.enter="addExclude" />
            <el-button size="small" @click="addExclude">添加</el-button>
          </div>
        </div>
        <div v-if="excludeDirty" class="flex items-center gap-2 text-xs">
          <span class="text-[color:var(--warn)]">规则已变更：新规则对增量监听立即生效，存量数据需重建索引才会应用。</span>
          <el-button size="small" type="primary" @click="rebuildAfterExcludes">立即重建</el-button>
        </div>
      </div>
    </el-card>

    <el-card shadow="never" class="mb-4">
      <template #header><span class="serif-title text-[14px]">检索<span class="fr-tag">FR-02</span></span></template>
      <div class="space-y-4">
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">拼音首字母检索</span>
          <el-switch v-model="pinyin" />
          <span class="text-xs text-gray-400">开启后内存 +400MB（千万级）</span>
        </div>
        <div v-if="pinyinDirty" class="flex items-center gap-2 text-xs">
          <span class="text-[color:var(--warn)]">拼音设置已变更：需重建索引生效。</span>
          <el-button size="small" type="primary" @click="applyPinyin">保存并重建</el-button>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">结果排序默认</span>
          <el-radio-group v-model="sort" size="small">
            <el-radio-button value="relevant">相关度</el-radio-button>
            <el-radio-button value="mtime">修改时间</el-radio-button>
            <el-radio-button value="size">大小</el-radio-button>
          </el-radio-group>
        </div>
      </div>
    </el-card>

    <el-card shadow="never" class="mb-4">
      <template #header><span class="serif-title text-[14px]">版本库<span class="fr-tag">FR-06 / 07</span></span></template>
      <div class="space-y-4">
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">快照库位置</span>
          <el-input size="small" class="!w-72" :model-value="versionStats.root || ''" readonly />
          <span class="text-xs text-gray-400 num-tab">{{ versionStats.blobs ?? '-' }} blob / {{ fmtBytes(versionStats.bytes ?? 0) }}</span>
        </div>
        <div class="flex items-start gap-3">
          <span class="w-44 text-sm pt-1">受管目录（自动快照）</span>
          <div class="flex flex-wrap gap-1 items-center">
            <template v-if="managedDirs.length">
              <el-tag v-for="d in managedDirs" :key="d" size="small" closable effect="plain" @close="removeManagedDir(d)">{{ d }}</el-tag>
            </template>
            <span v-else class="text-xs text-gray-400">未配置（自动快照关闭）</span>
            <el-input
              v-if="addingDir"
              ref="dirInput"
              v-model="newDir"
              size="small"
              class="!w-56"
              placeholder="如 D:\工作\产品（可省盘符）"
              @keyup.enter="addManagedDir"
              @blur="addManagedDir"
            />
            <el-button size="small" text :icon="Plus" @click="startAddDir">添加</el-button>
          </div>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">库容量告警阈值</span>
          <el-slider v-model="quota" class="!w-56" :max="50" show-input input-size="small" />
          <span class="text-xs text-gray-400">% 所在盘容量</span>
        </div>
      </div>
    </el-card>

    <el-card shadow="never" class="mb-4">
      <template #header>
        <div class="flex items-center gap-2">
          <span class="serif-title text-[14px]">USN 环境诊断<span class="fr-tag">FR-16</span></span>
          <el-button class="ml-auto" size="small" :loading="diagLoading" @click="runDiag">运行诊断</el-button>
        </div>
      </template>
      <div v-if="!diag" class="text-xs text-gray-400 leading-6">
        检测当前环境的 USN 能力：全量建库通道（MFT 枚举）、增量监听通道（USN 读取）与降级链路可用性。
        部分安全软件或系统策略会定向拦截 USN 系统调用——本诊断逐个 FSCTL 探测并给出判定。
      </div>
      <div v-else class="space-y-3">
        <el-alert
          :type="diag.verdict === 'ok' ? 'success' : diag.verdict === 'gated' ? 'warning' : 'error'"
          :closable="false"
          show-icon
          :title="diagTitle"
          :description="diagDesc"
        />
        <div class="grid grid-cols-2 gap-x-6 gap-y-1.5">
          <div v-for="p in diag.probes" :key="p.name" class="flex items-center gap-2 text-xs">
            <span class="inline-block w-1.5 h-1.5 rounded-full" :class="p.ok ? 'bg-[color:var(--moss-500)]' : 'bg-[color:var(--warn)]'"></span>
            <span class="text-[color:var(--ink-2)]">{{ p.name }}</span>
            <span class="ml-auto num-tab" :class="p.ok ? 'text-[color:var(--moss-600)]' : 'text-gray-400'">
              {{ p.ok ? '通过' : `err=${p.last_error}` }}
            </span>
          </div>
          <div class="flex items-center gap-2 text-xs">
            <span class="inline-block w-1.5 h-1.5 rounded-full" :class="diag.read_open ? 'bg-[color:var(--moss-500)]' : 'bg-[color:var(--warn)]'"></span>
            <span class="text-[color:var(--ink-2)]">增量读取（READ 直调）</span>
            <span class="ml-auto num-tab" :class="diag.read_open ? 'text-[color:var(--moss-600)]' : 'text-gray-400'">
              {{ diag.read_open ? '通过' : `err=${diag.read_error}` }}
            </span>
          </div>
          <div class="flex items-center gap-2 text-xs">
            <span class="inline-block w-1.5 h-1.5 rounded-full" :class="diag.fsutil_ok ? 'bg-[color:var(--moss-500)]' : 'bg-[color:var(--warn)]'"></span>
            <span class="text-[color:var(--ink-2)]">降级通道（fsutil）</span>
            <span class="ml-auto num-tab" :class="diag.fsutil_ok ? 'text-[color:var(--moss-600)]' : 'text-gray-400'">
              {{ diag.fsutil_ok ? '可用' : '不可用' }}
            </span>
          </div>
        </div>
      </div>
    </el-card>

    <el-card shadow="never">
      <template #header><span class="text-sm font-medium">关于</span></template>
      <div class="text-xs text-gray-500 space-y-1">
        <div>原型 v0.1 · 架构：Tauri + Rust + Vue3 + Element Plus + Tailwind</div>
        <div>管理员权限：已获取（MFT 枚举可用） · USN Journal：3/3 卷在线</div>
      </div>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { computed, inject, ref, watch, onMounted, type Ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus } from '@element-plus/icons-vue'
import { api } from '../api'

const vols = ref(['C', 'D', 'E'])
const tray = ref(true)
const pinyin = ref(true)
const pinyinBase = ref(true)
const pinyinDirty = ref(false)
const sort = ref('relevant')
const quota = ref(20)

// 拼音开关（M2）：读后端持久化；变更提示需重建
watch(pinyin, (v) => {
  pinyinDirty.value = v !== pinyinBase.value
})
async function applyPinyin() {
  try {
    await api.pinyinSet(pinyin.value)
    pinyinBase.value = pinyin.value
    pinyinDirty.value = false
  } catch (e) {
    ElMessage.error('保存失败：' + e)
    return
  }
  // 保存后直接重建（开关必须重建才生效）
  try {
    await api.rebuild()
    buildState.value.busy = true
    ElMessage.success(pinyin.value ? '已开启，建库中…' : '已关闭，建库中…')
  } catch (e) {
    ElMessage.warning(String(e))
  }
}
onMounted(async () => {
  try {
    pinyinBase.value = await api.pinyinGet()
    pinyin.value = pinyinBase.value
  } catch { /* 后端不可用时保持默认 */ }
})
const excludes = ref<string[]>([])
const newRule = ref('')
const excludeDirty = ref(false)
const excludeBase = ref<string>('')

async function persistExcludes() {
  try {
    await api.excludesSet(excludes.value)
    excludeBase.value = JSON.stringify(excludes.value)
    excludeDirty.value = excludeBase.value !== JSON.stringify(excludes.value) // 恒 false，保持语义清晰
  } catch (e) {
    ElMessage.warning(String(e))
  }
}
async function addExclude() {
  const r = newRule.value.trim()
  if (!r || excludes.value.includes(r)) {
    newRule.value = ''
    return
  }
  excludes.value.push(r)
  newRule.value = ''
  await persistExcludes()
  excludeDirty.value = true
}
async function removeExclude(r: string) {
  excludes.value = excludes.value.filter((x) => x !== r)
  await persistExcludes()
  excludeDirty.value = true
}
async function rebuildAfterExcludes() {
  excludeDirty.value = false
  try {
    await api.rebuild()
    buildState.value.busy = true
  } catch (e) {
    ElMessage.warning(String(e))
  }
}

/* ---------- 全量建库（T5.1）：状态由 App.vue 全局订阅（切页不丢），此处只注入展示 ---------- */
const buildState = inject<Ref<{ busy: boolean; progress: string; done: string; count: number; maxCount: number }>>(
  'buildState',
  ref({ busy: false, progress: '', done: '', count: 0, maxCount: 0 }),
)

async function rebuild() {
  try {
    await api.rebuild()
    buildState.value.busy = true
  } catch (e) {
    ElMessage.warning(String(e))
  }
}

/* ---------- 版本库（T6）：受管目录真实配置 + 快照库统计 ---------- */
import { nextTick } from 'vue'
import type { VersionStats } from '../api'
const versionStats = ref<Partial<VersionStats>>({})
const managedDirs = ref<string[]>([])
const addingDir = ref(false)
const newDir = ref('')
const dirInput = ref()

onMounted(async () => {
  try {
    const st = await api.versionStats()
    versionStats.value = st
    // 受管目录：后端（FM_MANAGED_DIRS）为初值，localStorage 叠加用户改动
    const saved = localStorage.getItem('fm.managed_dirs')
    managedDirs.value = saved ? JSON.parse(saved) : st.managed_dirs ?? []
  } catch { /* 快照库未就绪：保持空态 */ }
  // FR-16：排除规则从后端加载（excludes.json 或默认集）
  try {
    excludes.value = await api.excludesGet()
    excludeBase.value = JSON.stringify(excludes.value)
  } catch { /* 默认空 */ }
})

function persistManaged() {
  localStorage.setItem('fm.managed_dirs', JSON.stringify(managedDirs.value))
  api.versionSetManagedDirs(managedDirs.value).catch((e) => ElMessage.warning(String(e)))
}

function startAddDir() {
  addingDir.value = true
  nextTick(() => dirInput.value?.focus?.())
}

function addManagedDir() {
  const d = newDir.value.trim()
  if (!d) {
    addingDir.value = false
    return
  }
  if (!managedDirs.value.includes(d)) managedDirs.value.push(d)
  newDir.value = ''
  addingDir.value = false
  persistManaged()
  ElMessage.success('受管目录已更新（即时生效）')
}

function removeManagedDir(d: string) {
  managedDirs.value = managedDirs.value.filter((x) => x !== d)
  persistManaged()
}

function fmtBytes(n: number): string {
  if (!n) return '0 B'
  if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1073741824) return `${(n / 1048576).toFixed(1)} MB`
  return `${(n / 1073741824).toFixed(2)} GB`
}

/* ---------- USN 环境诊断（FR-16）---------- */
import type { UsnDiagnosis } from '../api'
const diag = ref<UsnDiagnosis | null>(null)
const diagLoading = ref(false)

const diagTitle = computed(() => {
  if (!diag.value) return ''
  if (diag.value.verdict === 'ok') return '环境正常：USN 全通道可用'
  if (diag.value.verdict === 'gated') return '环境受限：USN 被定向拦截，增量监听已自动降级（功能完整可用）'
  return 'USN 不可用：全量建库将走目录遍历降级，增量监听不可用'
})
const diagDesc = computed(() => {
  if (!diag.value) return ''
  if (diag.value.verdict === 'ok') return 'MFT 枚举与 USN 查询/读取均正常，索引与实时监听以最优路径运行。'
  if (diag.value.verdict === 'gated')
    return '指纹：良性 FSCTL 通过而 USN 系（36/44）报 err=1 —— 系统「USN 门禁」定向拦截。增量监听已自动切换到 fsutil 查询 + USN 直读链路（非管理员可用），全量建库走 MFT 枚举或目录遍历降级，功能不受影响。'
  return '所有 USN 通道均失败。请检查磁盘 USN Journal 是否被禁用（fsutil usn queryjournal D:），或以管理员运行一次建库。'
})

async function runDiag() {
  diagLoading.value = true
  try {
    diag.value = await api.usnDiagnose()
  } catch (e) {
    ElMessage.error(String(e))
  } finally {
    diagLoading.value = false
  }
}
</script>
