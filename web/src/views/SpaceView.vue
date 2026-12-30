<template>
  <div class="h-full overflow-auto p-4 space-y-4">
    <div class="flex items-center gap-2">
      <span class="text-sm font-medium">空间分析</span>
      <span class="src-pill wx">基于索引库聚合 · 只读</span>
      <el-button class="ml-auto" size="small" text :loading="loading" @click="load">刷新</el-button>
    </div>

    <!-- 卷级汇总：统计大数（素笺衬线） -->
    <div class="grid grid-cols-2 lg:grid-cols-3 gap-3">
      <el-card v-for="v in vols" :key="v.vol" shadow="never">
        <div class="text-xs text-gray-400 mb-1">{{ v.root }} 卷占用</div>
        <div class="serif-title text-[22px] leading-7">{{ fmtSize(v.total_size) }}</div>
        <div class="text-xs text-gray-400 mt-1">{{ v.files.toLocaleString() }} 文件 · {{ v.dirs.toLocaleString() }} 目录</div>
      </el-card>
      <el-card shadow="never">
        <div class="text-xs text-gray-400 mb-1">合计</div>
        <div class="serif-title text-[22px] leading-7">{{ fmtSize(grandTotal) }}</div>
        <div class="text-xs text-gray-400 mt-1">{{ grandFiles.toLocaleString() }} 文件</div>
      </el-card>
    </div>

    <!-- 大文件 Top 榜 -->
    <el-card shadow="never">
      <template #header><span class="serif-title text-[14px]">大文件 Top 50</span></template>
      <el-table :data="topFiles" size="small" :max-height="420" @row-click="(r: StatsFile) => locate(r)">
        <el-table-column type="index" width="44" />
        <el-table-column label="文件名" min-width="220">
          <template #default="{ row }">
            <span class="text-ellipsis">{{ row.name }}</span>
          </template>
        </el-table-column>
        <el-table-column label="所在卷" width="70">
          <template #default="{ row }">{{ row.root }}</template>
        </el-table-column>
        <el-table-column label="大小" width="100" sortable :sort-method="(a: StatsFile, b: StatsFile) => a.size - b.size">
          <template #default="{ row }">
            <span class="font-medium">{{ fmtSize(row.size) }}</span>
          </template>
        </el-table-column>
        <el-table-column label="修改时间" width="150">
          <template #default="{ row }">{{ fmtTime(row.mtime) }}</template>
        </el-table-column>
        <el-table-column label="操作" width="130">
          <template #default="{ row }">
            <el-button size="small" text type="primary" @click.stop="openPath(row)">打开</el-button>
            <el-button size="small" text @click.stop="revealPath(row)">所在目录</el-button>
          </template>
        </el-table-column>
      </el-table>
      <div class="text-xs text-gray-400 mt-2">点行定位到检索视图 · 打开/所在目录走系统 Shell</div>
    </el-card>

    <!-- 扩展名分布 -->
    <el-card shadow="never">
      <template #header><span class="serif-title text-[14px]">类型分布 · 按占用空间</span></template>
      <el-table :data="exts" size="small" :max-height="360">
        <el-table-column type="index" width="44" />
        <el-table-column label="类型" width="110">
          <template #default="{ row }">
            <span class="fr-tag">{{ row.ext }}</span>
          </template>
        </el-table-column>
        <el-table-column label="占用" width="110">
          <template #default="{ row }">
            <span class="font-medium">{{ fmtSize(row.total_size) }}</span>
          </template>
        </el-table-column>
        <el-table-column label="占比" min-width="200">
          <template #default="{ row }">
            <el-progress
              :percentage="Math.min(100, Math.round((row.total_size / Math.max(1, grandTotal)) * 100))"
              :stroke-width="8"
              :show-text="false"
            />
          </template>
        </el-table-column>
        <el-table-column label="文件数" width="110">
          <template #default="{ row }">{{ row.count.toLocaleString() }}</template>
        </el-table-column>
      </el-table>
    </el-card>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { api, type ExtStat, type StatsFile, type VolumeStat } from '../api'

const loading = ref(false)
const vols = ref<VolumeStat[]>([])
const topFiles = ref<StatsFile[]>([])
const exts = ref<ExtStat[]>([])

const grandTotal = computed(() => vols.value.reduce((a, v) => a + v.total_size, 0))
const grandFiles = computed(() => vols.value.reduce((a, v) => a + v.files, 0))

async function load() {
  loading.value = true
  try {
    const [v, t, e] = await Promise.all([api.statsVolumes(), api.statsTopFiles(undefined, 50), api.statsExts(20)])
    vols.value = v
    topFiles.value = t
    exts.value = e
  } finally {
    loading.value = false
  }
}
onMounted(load)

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
function fmtTime(t: number): string {
  return t ? new Date(t * 1000).toLocaleString('zh-CN', { hour12: false }) : '—'
}
function locate(_r: StatsFile) {
  // 大文件定位检索视图：经自定义事件交给 App（与原型 onLocateFile 同通道）
  window.dispatchEvent(new CustomEvent('prototype-select-file', { detail: { name: _r.name } }))
}
function openPath(r: StatsFile) {
  api.openPath(r.root + '\\' + r.name).catch(() => {})
}
function revealPath(r: StatsFile) {
  api.revealInExplorer(r.root + '\\' + r.name).catch(() => {})
}
</script>
