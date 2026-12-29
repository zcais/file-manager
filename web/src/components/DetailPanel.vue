<template>
  <div class="w-[320px] shrink-0 border-l border-gray-200 bg-white flex flex-col">
    <div class="flex items-center gap-2 p-3 border-b border-gray-200">
      <el-icon :size="18" color="#2b7cd9"><Document /></el-icon>
      <span class="text-sm font-medium text-ellipsis">{{ file.name }}</span>
      <el-button class="ml-auto" :icon="Close" text size="small" @click="emit('close')" />
    </div>

    <div class="flex-1 overflow-auto p-3 space-y-4">
      <div class="flex gap-2">
        <el-button size="small" type="primary" class="flex-1">打开</el-button>
        <el-button size="small" class="flex-1">所在目录</el-button>
        <el-button size="small" type="danger" plain>删除</el-button>
      </div>

      <el-descriptions :column="1" border size="small">
        <el-descriptions-item label="FRN">{{ file.frn }}</el-descriptions-item>
        <el-descriptions-item label="路径">
          <span class="text-xs break-all">{{ file.path }}</span>
        </el-descriptions-item>
        <el-descriptions-item label="大小">{{ fmtSize(file.size ?? (file.sizeMB ? file.sizeMB * 1048576 : 0)) }}</el-descriptions-item>
        <el-descriptions-item label="修改时间">{{ fmtTime(file.mtime) }}</el-descriptions-item>
        <el-descriptions-item label="硬链接数">{{ file.links }}（同 FRN 路径）</el-descriptions-item>
        <el-descriptions-item label="来源">{{ file.source ?? '本机' }}</el-descriptions-item>
        <el-descriptions-item label="标签">
          <el-tag size="small" type="warning" effect="plain">重点</el-tag>
        </el-descriptions-item>
      </el-descriptions>

      <div v-if="file.group">
        <div class="text-xs text-gray-500 mb-1">版本组</div>
        <el-button size="small" type="primary" plain class="w-full" @click="emit('go-versions')">
          {{ file.group }} → 查看时间线
        </el-button>
      </div>

      <div>
        <div class="text-xs text-gray-500 mb-1">预览</div>
        <div class="h-36 rounded border border-dashed border-gray-300 flex items-center justify-center text-xs text-gray-400">
          图片/文本秒级预览区（Office 属性级）
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { Close, Document } from '@element-plus/icons-vue'
import type { FileHit } from '../mock/data'

defineProps<{ file: FileHit }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'go-versions'): void }>()

// 真实数据（BrowseView/SearchView dispatch）：size=字节、mtime=Unix 秒；
// mock 数据：sizeMB=MB、mtime=字符串。双格式兼容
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
function fmtTime(t: number | string): string {
  if (typeof t === 'string') return t
  if (!t) return '—'
  return new Date(t * 1000).toLocaleString('zh-CN', { hour12: false })
}
</script>
