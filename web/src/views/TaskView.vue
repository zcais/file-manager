<template>
  <div class="h-full flex flex-col p-4 gap-3 overflow-hidden">
    <div class="flex items-center gap-2">
      <span class="text-sm font-medium">后台任务</span>
      <span class="src-pill wx">耗时操作不阻塞界面</span>
      <div class="ml-auto flex gap-2">
        <el-button size="small" :icon="Plus" @click="addTask">模拟新建任务</el-button>
        <el-button size="small" text>暂停全部</el-button>
      </div>
    </div>

    <el-card v-for="(t, i) in tasks" :key="t.name" shadow="never">
      <div class="flex items-center gap-3 mb-2">
        <span class="text-sm font-medium">{{ t.name }}</span>
        <el-tag size="small" :type="t.state === 'running' ? 'primary' : t.state === 'done' ? 'success' : 'warning'" effect="plain">
          {{ t.state === 'running' ? '进行中' : t.state === 'done' ? '已完成' : '已暂停' }}
        </el-tag>
        <span class="text-xs text-gray-400 text-ellipsis">{{ t.detail }}</span>
        <div class="ml-auto flex gap-1 shrink-0">
          <el-button v-if="t.state === 'running'" size="small" text type="warning" @click="t.state = 'paused'">暂停</el-button>
          <el-button v-if="t.state === 'paused'" size="small" text type="primary" @click="t.state = 'running'">继续</el-button>
          <el-button v-if="t.state !== 'done'" size="small" text type="danger" @click="cancel(i)">取消</el-button>
        </div>
      </div>
      <el-progress :percentage="t.progress" :status="t.state === 'done' ? 'success' : undefined" :stroke-width="8" />
    </el-card>

    <div class="text-xs text-gray-400">真实系统中：MFT 全量枚举 / 快速与全量哈希 / 硬链接化 / 批量操作均在此展示，可暂停、可取消、取消不留半成品（先建链后删除流程保证）。</div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Plus } from '@element-plus/icons-vue'
import { initialTasks, type TaskItem } from '../mock/data'

const emit = defineEmits<{ (e: 'running-changed', n: number): void }>()
const tasks = ref<TaskItem[]>([...initialTasks])

function notify() {
  emit('running-changed', tasks.value.filter((t) => t.state === 'running').length)
}
function cancel(i: number) {
  tasks.value.splice(i, 1)
  notify()
}
function addTask() {
  tasks.value.unshift({
    name: '全量哈希 · 手动触发',
    state: 'running',
    progress: 5,
    detail: '队列 3,204 · 限速 2 并发'
  })
  notify()
}

onMounted(notify)

// 进度模拟跳动
setInterval(() => {
  tasks.value.forEach((t) => {
    if (t.state === 'running' && t.progress < 100) t.progress = Math.min(100, t.progress + 1)
  })
  notify()
}, 1500)
</script>
