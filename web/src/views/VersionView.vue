<template>
  <div class="h-full flex min-h-0">
    <!-- 版本组列表 -->
    <div class="w-72 border-r border-gray-200 overflow-auto p-3 group-panel">
      <div class="text-xs text-[color:var(--ink-3)] mb-2 tracking-widest">版本组（按归一化名聚类）</div>
      <div
        v-for="g in groups"
        :key="g.id"
        class="p-2.5 mb-2 rounded-lg border cursor-pointer gcard transition-colors"
        :class="g.id === current ? 'gcard-on' : 'gcard-off'"
        @click="current = g.id"
      >
        <div class="flex items-center gap-2">
          <span class="serif-title text-[13px]">{{ g.name }}</span>
        </div>
        <div class="text-xs text-[color:var(--ink-3)] mt-1 num-tab">{{ g.count }} 个版本 · 最新 {{ g.latestTime }}</div>
        <span class="src-pill mt-1.5 inline-block" :class="g.source.includes('微信') ? 'wx' : 'lo'">{{ g.source }}</span>
      </div>
    </div>

    <!-- 时间线详情 -->
    <div class="flex-1 min-w-0 p-4 overflow-auto">
      <div class="flex items-center gap-3 mb-1">
        <h3 class="serif-title text-[15px]">产品规划报告 · 版本时间线</h3>
        <span class="src-pill wx">微信接收自动聚类</span>
        <div class="ml-auto flex gap-2">
          <el-button size="small" :icon="Sort">按时间</el-button>
          <el-button size="small" type="primary" :disabled="selected.length < 2" @click="diffVisible = true">
            对比所选（{{ selected.length }}）
          </el-button>
        </div>
      </div>
      <div class="text-xs text-[color:var(--ink-3)] mb-4">
        聚类零额外磁盘占用 · 新副本落地 5 秒内自动入组 · 快照入库：聊天接收目录=硬链接零拷贝，活动文档=复制
      </div>

      <el-checkbox-group v-model="selected">
        <el-timeline class="pl-1">
          <el-timeline-item
            v-for="v in versions"
            :key="v.frn"
            :timestamp="v.time"
            :type="v.latest ? 'primary' : undefined"
            :hollow="!v.latest"
            placement="top"
          >
            <template #dot>
              <span v-if="v.latest" class="ink-spot vdot-latest"></span>
            </template>
            <div class="p-3 rounded-lg border mb-1 tcard transition-shadow" :class="v.latest ? 'tcard-latest' : 'tcard-plain'">
              <div class="flex items-center gap-2 flex-wrap">
                <el-checkbox :label="v.frn" :value="v.frn">{{ '' }}</el-checkbox>
                <span class="serif-title vtag">{{ v.label }}</span>
                <el-tag v-if="v.latest" size="small" type="primary">最新版</el-tag>
                <el-tag v-if="v.current" size="small" type="success" effect="plain">当前路径</el-tag>
                <span class="src-pill" :class="v.snapMode === '硬链接' ? 'dd' : v.snapMode === '复制' ? 'lo' : 'dd'">{{ v.snapMode }}</span>
                <span class="text-xs text-[color:var(--ink-3)] ml-auto hash-mono">BLAKE3 {{ v.hash }}</span>
              </div>
              <div class="text-xs text-[color:var(--ink-3)] mt-1 text-ellipsis">{{ v.path }}</div>
              <div class="flex items-center gap-3 mt-2 text-xs text-[color:var(--ink-2)]">
                <span class="num-tab">{{ v.sizeMB.toFixed(1) }} MB</span>
                <span>来源：{{ v.source }}</span>
                <div class="ml-auto flex gap-1">
                  <el-button size="small" text type="primary" @click="emit('locate', toFileHit(v))">定位</el-button>
                  <el-button size="small" text>打开</el-button>
                  <el-button size="small" text type="warning" :disabled="!v.latest">恢复此版</el-button>
                </div>
              </div>
            </div>
          </el-timeline-item>
        </el-timeline>
      </el-checkbox-group>
    </div>

    <!-- 对比弹层：挂 body 层，不受滚动容器裁切 -->
    <el-dialog v-model="diffVisible" title="版本对比 · v3 → v4" width="560px" append-to-body>
      <el-descriptions :column="2" border size="small">
        <el-descriptions-item label="大小">3.9 MB → 4.2 MB（+0.3）</el-descriptions-item>
        <el-descriptions-item label="修改时间">06-18 09:15 → 06-20 14:32</el-descriptions-item>
        <el-descriptions-item label="哈希">c47d…9a → d902…4f（内容不同）</el-descriptions-item>
        <el-descriptions-item label="类型">Office 文档 · 仅属性级对比</el-descriptions-item>
      </el-descriptions>
      <div class="mt-3 text-xs text-gray-400">文本类文件（txt/md/代码）将显示行级 diff；恢复旧版前当前版会自动先入快照。</div>
      <template #footer>
        <el-button @click="diffVisible = false">关闭</el-button>
        <el-button type="warning">恢复 v4 为当前版</el-button>
      </template>
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { Sort } from '@element-plus/icons-vue'
import { versionsOfReport, type FileHit, type VersionItem } from '../mock/data'

const emit = defineEmits<{ (e: 'locate', f: FileHit): void }>()

const groups = [
  { id: 'g1', name: '产品规划报告', count: 5, latestTime: '06-20', source: '含微信 3 版' },
  { id: 'g2', name: '市场分析报告', count: 5, latestTime: '05-30', source: '含微信 3 版' },
  { id: 'g3', name: '部门预算表', count: 2, latestTime: '02-14', source: '本机' }
]
const current = ref('g1')
const selected = ref<string[]>([])
const diffVisible = ref(false)

const versions = computed(() => versionsOfReport)

function toFileHit(v: VersionItem): FileHit {
  return { frn: v.frn, name: '2025年产品规划报告.docx', path: v.path, ext: 'docx', sizeMB: v.sizeMB, mtime: v.time, links: 1 }
}
</script>

<style scoped>
/* 素笺对齐：分组卡 + 时间线卡片 + 墨晕节点（S7 全稿唯一高光） */
.group-panel {
  background: var(--panel);
  border-color: var(--line-soft);
}
.gcard {
  background: var(--panel);
  border-color: var(--line);
  box-shadow: var(--sh-1);
}
.gcard:hover {
  border-color: var(--moss-300);
}
.gcard-on {
  border-color: var(--moss-500) !important;
  background: var(--moss-50);
  box-shadow: var(--sh-1), 0 0 0 1px var(--moss-500);
}
.gcard-off {
  border-color: var(--line);
}
.tcard {
  background: var(--panel);
  border-color: var(--line);
  box-shadow: var(--sh-1);
}
.tcard-latest {
  border-color: var(--moss-300);
  box-shadow: var(--sh-1), 0 2px 10px rgba(107, 125, 90, 0.1);
}
.vtag {
  font-size: var(--fs-11);
  color: var(--ink);
  background: var(--panel-2);
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 1px 9px;
  font-variant-numeric: lining-nums tabular-nums;
}
.hash-mono {
  font-family: var(--font-mono);
}
.num-tab {
  font-variant-numeric: tabular-nums;
}
/* S7 墨晕节点：最新版专属，苔绿径向 + 双层光晕 */
.vdot-latest {
  display: inline-block;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: radial-gradient(circle at 38% 32%, var(--moss-500), var(--moss-700));
  box-shadow:
    0 0 0 4px var(--moss-100),
    0 0 0 5px rgba(110, 122, 98, 0.15);
}
</style>
