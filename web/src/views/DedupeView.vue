<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-hidden">
    <!-- 收益统计（S11 数字滚动：首次进入触发一次） -->
    <div class="flex gap-3">
      <el-card v-for="s in stats" :key="s.label" shadow="never" class="flex-1">
        <div class="text-xs text-[color:var(--ink-3)] tracking-wide">{{ s.label }}</div>
        <div class="stat-num mt-1" :style="{ color: s.color }">{{ s.display }}</div>
      </el-card>
    </div>

    <div class="flex items-center gap-2">
      <span class="text-sm font-medium">重复文件组（全量哈希确认，同内容多路径）</span>
      <el-tag size="small" type="info" effect="plain">硬链接方案：同卷 NTFS · 先建链后删除 · 可随时反悔</el-tag>
      <el-button class="ml-auto" size="small" type="primary" :disabled="!picked.length">
        硬链接化所选组（{{ picked.length }}）
      </el-button>
    </div>

    <el-table :data="dupGroups" size="small" @selection-change="(rows: DupGroup[]) => (picked = rows)">
      <el-table-column type="selection" width="42" />
      <el-table-column label="组" width="80">
        <template #default="{ row }"><span class="text-xs text-gray-400">{{ row.id }}</span></template>
      </el-table-column>
      <el-table-column label="内容哈希" width="110">
        <template #default="{ row }"><span class="text-xs">{{ row.hash }}</span></template>
      </el-table-column>
      <el-table-column label="单份大小" width="100">
        <template #default="{ row }">{{ row.sizeMB.toFixed(1) }} MB</template>
      </el-table-column>
      <el-table-column label="副本数" width="80" prop="count" />
      <el-table-column label="可释放空间" width="120">
        <template #default="{ row }"><span class="text-orange-500 font-medium">{{ row.wasteMB.toFixed(1) }} MB</span></template>
      </el-table-column>
      <el-table-column prop="volume" label="分布" width="110" />
      <el-table-column label="路径明细" min-width="300">
        <template #default="{ row }">
          <div v-for="p in row.paths" :key="p" class="text-xs text-gray-500 text-ellipsis">· {{ p }}</div>
        </template>
      </el-table-column>
      <el-table-column label="操作" width="150">
        <template #default="{ row }">
          <el-button size="small" text type="primary">预览收益</el-button>
          <el-button size="small" text type="danger">忽略</el-button>
        </template>
      </el-table-column>
    </el-table>

    <el-alert type="warning" :closable="false" show-icon title="安全边界" description="跨卷副本无法硬链接（NTFS 限制），将标记为「仅可删除冗余」；链接化后任一路径删除不影响数据，仅当全部链接删除才释放空间；检测到原地写入会自动解链保护。" />
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { dupGroups, type DupGroup } from '../mock/data'

const picked = ref<DupGroup[]>([])
// S11 数字滚动：rAF 指数缓出（e=1-2^(-10p)），仅首次进入触发
const stats = ref([
  { label: '可释放空间', target: 215.6, suffix: ' MB', display: '0.0 MB', color: 'var(--warn)' },
  { label: '重复组', target: 3, suffix: ' 组 / 10 个副本', display: '0 组 / 10 个副本', color: 'var(--ink)' },
  { label: '已硬链接化', target: 18, suffix: ' 组（省 1.2 GB）', display: '0 组（省 1.2 GB）', color: 'var(--ok)' }
])
const rolled = { done: false }

function rollNum(stat: (typeof stats.value)[number]) {
  const to = stat.target, dur = 600, t0 = performance.now(), isFloat = !Number.isInteger(to)
  const step = (t: number) => {
    const p = Math.min((t - t0) / dur, 1)
    const e = 1 - Math.pow(2, -10 * p)
    stat.display = (isFloat ? (to * e).toFixed(1) : Math.round(to * e).toLocaleString('zh-CN')) + stat.suffix
    if (p < 1) requestAnimationFrame(step)
  }
  requestAnimationFrame(step)
}

onMounted(() => {
  if (rolled.done) return
  rolled.done = true
  stats.value.forEach(rollNum)
})
</script>
