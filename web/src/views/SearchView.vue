<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-auto">
    <!-- 过滤器条：模拟搜索语法快捷入口 -->
    <div class="flex items-center gap-2">
      <el-select v-model="extFilter" size="small" class="w-28" clearable placeholder="类型">
        <el-option v-for="e in ['docx', 'pdf', 'xlsx', 'html', '全部']" :key="e" :label="e" :value="e" />
      </el-select>
      <el-select v-model="timeFilter" size="small" class="w-32" clearable placeholder="修改时间">
        <el-option v-for="t in ['今天', '本周', '本月', '今年']" :key="t" :label="t" :value="t" />
      </el-select>
      <el-select v-model="sizeFilter" size="small" class="w-32" clearable placeholder="大小">
        <el-option v-for="s in ['>100MB', '>1GB', '<1MB']" :key="s" :label="s" :value="s" />
      </el-select>
      <el-checkbox v-model="pinyin" size="small">拼音首字母（hysd → 会议纪要）</el-checkbox>
      <span class="ml-auto text-xs text-[color:var(--ink-3)]">命中 <b class="text-[color:var(--moss-600)]">128,442</b> 项 · 显示前 200</span>
    </div>

    <!-- 结果表：虚拟滚动示意（原型用分页表格模拟）；行落纸/墨晕由全局 .el-table__row 动画接管 -->
    <el-table :data="rows" size="small" class="flex-1 search-table" highlight-current-row @row-click="onRow">
      <el-table-column label="文件名" min-width="300">
        <template #default="{ row }">
          <div class="flex items-center gap-2">
            <el-icon :size="16" :color="extColor(row.ext)"><Document /></el-icon>
            <span class="text-ellipsis" v-html="highlight(row.name)"></span>
            <el-tag v-if="row.tag" size="small" effect="plain" type="warning">{{ row.tag }}</el-tag>
          </div>
        </template>
      </el-table-column>
      <el-table-column prop="path" label="路径" min-width="360" show-overflow-tooltip />
      <el-table-column label="大小" width="90">
        <template #default="{ row }"><span class="num-tab">{{ row.sizeMB.toFixed(1) }} MB</span></template>
      </el-table-column>
      <el-table-column prop="mtime" label="修改时间" width="140" />
      <el-table-column label="来源" width="100">
        <template #default="{ row }">
          <span class="src-pill" :class="sourceClass(row.source)">{{ row.source }}</span>
        </template>
      </el-table-column>
      <el-table-column label="版本组" min-width="160">
        <template #default="{ row }">
          <el-link v-if="row.group" type="primary" :underline="false" @click.stop="$emit('go-versions')">
            <el-icon class="mr-1"><Clock /></el-icon>{{ row.group }}
          </el-link>
          <span v-else class="text-[color:var(--ink-3)]">—</span>
        </template>
      </el-table-column>
    </el-table>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { Document, Clock } from '@element-plus/icons-vue'
import { mockSearch, type FileHit } from '../mock/data'

defineProps<{ query: string }>()
defineEmits<{ (e: 'go-versions'): void; (e: 'select', f: FileHit): void }>()

const extFilter = ref('docx')
const timeFilter = ref('')
const sizeFilter = ref('')
const pinyin = ref(true)

const all = mockSearch('报告 ext:pdf')
const rows = computed(() =>
  all.filter((f) => !extFilter.value || extFilter.value === '全部' || f.ext === extFilter.value)
)

const extColor = (e: string) =>
  ({ docx: '#2b7cd9', pdf: '#d93025', xlsx: '#1e7145', html: '#e37d00' } as Record<string, string>)[e] || '#909399'

// 素笺来源胶囊分类（wx 微信绿 / dd 钉钉琥珀 / lo 本机灰）
const sourceClass = (s?: string) =>
  s?.includes('微信') ? 'wx' : s?.includes('钉钉') ? 'dd' : 'lo'

// S4 墨晕高亮：命中词包 <mark>，入场由全局 CSS ink-bloom 接管
const highlight = (name: string) => name.replaceAll('报告', '<mark>报告</mark>')

const onRow = (row: FileHit) => {
  // 行点击 → 详情面板（App 级）
  document.dispatchEvent(new CustomEvent('prototype-select-file', { detail: row }))
}
</script>

<style scoped>
.num-tab {
  font-variant-numeric: tabular-nums;
}
</style>
