<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-hidden">
    <!-- 收益统计（S11 数字滚动：扫描完成后触发） -->
    <div class="flex gap-3">
      <el-card v-for="s in stats" :key="s.label" shadow="never" class="flex-1">
        <div class="text-xs text-[color:var(--ink-3)] tracking-wide">{{ s.label }}</div>
        <div class="stat-num mt-1" :style="{ color: s.color }">{{ s.display }}</div>
      </el-card>
    </div>

    <div class="flex items-center gap-2">
      <span class="text-sm font-medium">重复文件组（全量哈希确认，同内容多路径）</span>
      <el-tag size="small" type="info" effect="plain">硬链接方案：同卷 NTFS · 先建链后替换 · 双侧原地写防护</el-tag>
      <el-button class="ml-auto" size="small" :loading="scanning" @click="scanRoots">
        {{ groups.length ? '重新扫描' : '开始扫描' }}
      </el-button>
      <el-button size="small" type="primary" :disabled="!picked.length" @click="linkPicked">
        硬链接化所选组（{{ picked.length }}）
      </el-button>
    </div>

    <div v-if="!groups.length && !scanning" class="text-xs text-gray-400 leading-6">
      尚未扫描。点上方「开始扫描」对当前卷（D:\）做重复文件扫描：size 粗筛 → 前 4KB 哈希 → 全量 blake3，全量哈希确认后才入组。
    </div>

    <el-table v-if="groups.length" :data="groups" size="small" v-loading="scanning" @selection-change="(rows: DupGroupDto[]) => (picked = rows)">
      <el-table-column type="selection" width="42" />
      <el-table-column label="内容哈希" width="110">
        <template #default="{ row }"><span class="text-xs">{{ row.hash.slice(0, 8) }}</span></template>
      </el-table-column>
      <el-table-column label="单份大小" width="100">
        <template #default="{ row }">{{ fmtSize(row.size) }}</template>
      </el-table-column>
      <el-table-column label="副本数" width="80">
        <template #default="{ row }">{{ row.paths.length }}</template>
      </el-table-column>
      <el-table-column label="可释放空间" width="120">
        <template #default="{ row }"><span class="text-orange-500 font-medium">{{ fmtSize(row.waste_bytes) }}</span></template>
      </el-table-column>
      <el-table-column label="路径明细" min-width="300">
        <template #default="{ row }">
          <div v-for="(p, i) in row.paths" :key="p.path" class="text-xs text-gray-500 text-ellipsis">
            {{ i === 0 ? '· 保全：' : '· 链接：' }}{{ p.path }}
          </div>
        </template>
      </el-table-column>
    </el-table>

    <el-alert
      v-if="lastLink"
      type="success"
      :closable="true"
      show-icon
      :title="`已硬链接化 ${lastLink.linked.length} 条` + (lastLink.failed.length ? `，失败 ${lastLink.failed.length} 条（见日志）` : '')"
    />
    <el-alert type="warning" :closable="false" show-icon title="安全边界" description="跨卷副本无法硬链接（NTFS 限制）；链接化后任一路径删除不影响数据，仅当全部链接删除才释放空间；扫描后内容有变（原地写入）的文件自动跳过保护。" />
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { ElMessage, ElMessageBox } from 'element-plus'
import { api, type DupGroupDto, type DupPathDto } from '../api'

const groups = ref<DupGroupDto[]>([])
const picked = ref<DupGroupDto[]>([])
const scanning = ref(false)
const lastLink = ref<{ linked: string[]; failed: [string, string][] } | null>(null)

const stats = ref([
  { label: '可释放空间', target: 0, suffix: '', display: '—', color: 'var(--warn)' },
  { label: '重复组', target: 0, suffix: ' 组', display: '—', color: 'var(--ink)' },
  { label: '冗余副本', target: 0, suffix: ' 个副本', display: '—', color: 'var(--ink)' }
])

/* S11 数字滚动：rAF 指数缓出（e=1-2^(-10p)），600ms；素笺动效定稿保留 */
function rollNum(stat: (typeof stats.value)[number]) {
  const isFloat = !Number.isInteger(stat.target)
  const to = stat.target, dur = 600, t0 = performance.now()
  if (to === 0) {
    stat.display = (isFloat ? '0.0' : '0') + stat.suffix
    return
  }
  const step = (t: number) => {
    const p = Math.min((t - t0) / dur, 1)
    const e = 1 - Math.pow(2, -10 * p)
    stat.display = (isFloat ? (to * e).toFixed(1) : Math.round(to * e).toLocaleString('zh-CN')) + stat.suffix
    if (p < 1) requestAnimationFrame(step)
  }
  requestAnimationFrame(step)
}

async function scanRoots() {
  scanning.value = true
  lastLink.value = null
  try {
    // roots 空 = 当前卷根全卷扫描
    groups.value = await api.dedupeScan([])
    const waste = groups.value.reduce((a, g) => a + g.waste_bytes, 0)
    const copies = groups.value.reduce((a, g) => a + g.paths.length - 1, 0)
    stats.value = [
      { label: '可释放空间', target: waste, suffix: '', display: fmtSize(waste), color: 'var(--warn)' },
      { label: '重复组', target: groups.value.length, suffix: ' 组', display: `${groups.value.length} 组`, color: 'var(--ink)' },
      { label: '冗余副本', target: copies, suffix: ' 个副本', display: `${copies} 个副本`, color: 'var(--ink)' }
    ]
    stats.value.forEach(rollNum)
    if (!groups.value.length) ElMessage.success('扫描完成：当前卷未发现重复文件')
  } catch (e) {
    ElMessage.error(String(e))
  } finally {
    scanning.value = false
  }
}

async function linkPicked() {
  try {
    await ElMessageBox.confirm(
      `将对所选 ${picked.value.length} 组执行硬链接化：每组保留第一份内容，其余路径替换为指向它的硬链接（先建链后替换，任何一步失败原文件保留）。`,
      '硬链接化确认',
      { confirmButtonText: '执行', cancelButtonText: '取消', type: 'warning' },
    )
  } catch {
    return
  }
  let linked = 0
  const failed: [string, string][] = []
  try {
    for (const g of picked.value) {
      const keep: DupPathDto = g.paths[0]
      const r = await api.dedupeLinkGroup(keep, g.paths.slice(1))
      linked += r.linked.length
      failed.push(...r.failed)
    }
    lastLink.value = { linked: Array(linked).fill(''), failed }
    if (failed.length) ElMessage.warning(`完成：${linked} 条成功，${failed.length} 条失败`)
    else ElMessage.success(`完成：${linked} 条已硬链接化（数据零变化，磁盘占用即刻下降）`)
    await scanRoots()
  } catch (e) {
    ElMessage.error(String(e))
  }
}

function fmtSize(n: number): string {
  if (n == null) return '-'
  if (n < 1024) return `${n} B`
  if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`
  if (n < 1073741824) return `${(n / 1048576).toFixed(1)} MB`
  return `${(n / 1073741824).toFixed(2)} GB`
}
</script>

<style scoped>
.stat-num {
  font-size: 22px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
</style>
