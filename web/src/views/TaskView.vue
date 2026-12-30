<script setup lang="ts">
import { computed, inject, onMounted, ref, type Ref } from 'vue'
import { api, type IndexStatus, type SnapshotInfo } from '../api'

// 全局建库状态（App.vue provide，切页不丢）
const buildState = inject<Ref<{ busy: boolean; done: string; count: number }>>(
  'buildState',
  ref({ busy: false, done: '', count: 0 }),
)

const status = ref<IndexStatus | null>(null)
const lastSnapshot = ref<SnapshotInfo | null>(null)

async function refresh() {
  try {
    status.value = await api.status()
  } catch { /* 后端未就绪时静默 */ }
  try {
    const snaps = await api.versionListSnapshots()
    lastSnapshot.value = snaps.length ? snaps[0] : null
  } catch { /* 版本库可能未初始化 */ }
}
onMounted(refresh)
defineExpose({ refresh })

const runningCount = computed(() => (buildState.value.busy ? 1 : 0))
</script>

<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-auto">
    <div class="flex items-center gap-2">
      <span class="text-sm font-medium">后台任务</span>
      <span class="src-pill wx">耗时操作不阻塞界面</span>
      <el-button class="ml-auto" size="small" text @click="refresh">刷新</el-button>
    </div>

    <!-- 全量索引（真实：来自全局建库状态） -->
    <el-card v-if="buildState.busy" shadow="never">
      <div class="flex items-center gap-3 mb-2">
        <span class="text-sm font-medium">全量索引 · 多卷迭代</span>
        <el-tag size="small" effect="plain">进行中</el-tag>
        <span class="text-xs text-gray-400 text-ellipsis">已入库 {{ buildState.count.toLocaleString() }} 项</span>
      </div>
      <el-progress :percentage="Math.min(95, Math.round((buildState.count / 8000000) * 100))" indeterminate :stroke-width="8" />
      <div class="text-xs text-gray-400 mt-1">建库进度为已入库条数（总预估 ~800 万），完成后自动换库生效</div>
    </el-card>
    <el-card v-else-if="buildState.done" shadow="never">
      <div class="flex items-center gap-3 mb-2">
        <span class="text-sm font-medium">全量索引</span>
        <el-tag size="small" type="success" effect="plain">已完成</el-tag>
        <span class="text-xs text-gray-400 text-ellipsis">{{ buildState.done }}</span>
      </div>
      <el-progress :percentage="100" status="success" :stroke-width="8" />
    </el-card>

    <!-- 版本快照（真实：最近一次快照结果） -->
    <el-card v-if="lastSnapshot" shadow="never">
      <div class="flex items-center gap-3 mb-2">
        <span class="text-sm font-medium">版本快照 · 受管目录</span>
        <el-tag size="small" type="success" effect="plain">已完成</el-tag>
        <span class="text-xs text-gray-400 text-ellipsis">
          #{{ lastSnapshot.id }} · {{ lastSnapshot.trigger }} · {{ lastSnapshot.file_count.toLocaleString() }} 文件 ·
          {{ (lastSnapshot.total_bytes / 1048576).toFixed(1) }} MB ·
          {{ new Date(lastSnapshot.taken_at * 1000).toLocaleString() }}
        </span>
      </div>
      <el-progress :percentage="100" status="success" :stroke-width="8" />
    </el-card>

    <!-- 索引现状（真实：index_status） -->
    <el-card v-if="status" shadow="never">
      <div class="flex items-center gap-3 mb-2">
        <span class="text-sm font-medium">索引现状</span>
        <el-tag size="small" :type="status.listening ? 'success' : 'warning'" effect="plain">
          {{ status.listening ? '监听中' : '监听未启动' }}
        </el-tag>
      </div>
      <div class="text-xs text-gray-400 leading-6">
        <div v-for="v in status.volumes" :key="v.vol">
          {{ v.root }} —— {{ v.rows.toLocaleString() }} 项
        </div>
        <div v-if="!status.volumes?.length">索引为空（尚未建库）</div>
      </div>
    </el-card>

    <div class="text-xs text-gray-400">
      真实后台任务（建库 / 快照 / 去重扫描）完成后将在此展示进度与结果。暂停/取消能力将随 FR-17 任务中心的去重扫描任务一并引入。
    </div>
  </div>
</template>
