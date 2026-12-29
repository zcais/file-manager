<template>
  <div data-zid="z509649" class="h-full p-6 overflow-auto max-w-[930px] mx-auto">
    <h3 class="text-[15px] font-semibold mb-4">设置</h3>

    <el-card shadow="never" class="mb-4">
      <template #header><span class="serif-title text-[14px]">索引与监控<span class="fr-tag">FR-01 / 03 / 16</span></span></template>
      <div class="space-y-4">
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">全量建库（枚举 MFT / 降级遍历）</span>
          <el-button type="primary" size="small" :loading="building" @click="rebuild">开始建库</el-button>
          <span v-if="progress" class="text-xs text-[color:var(--moss-600)] num-tab">{{ progress }}</span>
        </div>
        <div v-if="doneMsg" class="text-xs text-[color:var(--ink-3)] num-tab">{{ doneMsg }}</div>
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
            <el-tag v-for="r in excludes" :key="r" closable size="small" @close="excludes = excludes.filter((x) => x !== r)">{{ r }}</el-tag>
            <el-input v-model="newRule" size="small" class="!w-40" placeholder="新增规则，如 D:\\VM" @keyup.enter="addRule" />
          </div>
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
          <el-input size="small" class="!w-72" model-value="D:\\FileManagerStore\\blobs" />
          <el-button size="small">更改</el-button>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">受管目录（自动快照）</span>
          <div class="flex flex-wrap gap-1">
            <el-tag size="small" type="success" effect="plain">微信接收目录（默认）</el-tag>
            <el-tag size="small" closable>D:\\工作\\产品</el-tag>
            <el-button size="small" text :icon="Plus">添加</el-button>
          </div>
        </div>
        <div class="flex items-center gap-3">
          <span class="w-44 text-sm">库容量告警阈值</span>
          <el-slider v-model="quota" class="!w-56" :max="50" show-input input-size="small" />
          <span class="text-xs text-gray-400">% 所在盘容量</span>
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
import { onMounted, onUnmounted, ref } from 'vue'
import { ElMessage } from 'element-plus'
import { Plus } from '@element-plus/icons-vue'
import { api, events } from '../api'

const vols = ref(['C', 'D', 'E'])
const tray = ref(true)
const pinyin = ref(true)
const sort = ref('relevant')
const quota = ref(20)
const excludes = ref(['C:\\Windows', '$RECYCLE.BIN', '*.tmp', 'D:\\VM'])
const newRule = ref('')
function addRule() {
  if (newRule.value) {
    excludes.value.push(newRule.value)
    newRule.value = ''
  }
}

/* ---------- 全量建库（T5.1）：进度事件实时显示 ---------- */
const building = ref(false)
const progress = ref('')
const doneMsg = ref('')
const offs: (() => void)[] = []
onMounted(async () => {
  offs.push(await events.onRebuildProgress((p) => (progress.value = `${p.message}`)))
  offs.push(await events.onRebuildBusy((b) => (building.value = b)))
  offs.push(
    await events.onRebuildDone((d) => {
      building.value = false
      progress.value = ''
      doneMsg.value = `建库完成：${d.count.toLocaleString()} 项 · ${d.seconds.toFixed(1)}s · 路线 ${d.route === 'mft' ? 'MFT 枚举' : '目录遍历'}`
      ElMessage.success('索引已就绪')
    })
  )
  offs.push(
    await events.onRebuildError((msg) => {
      building.value = false
      progress.value = ''
      ElMessage.error(msg)
    })
  )
})
onUnmounted(() => offs.forEach((f) => f()))

async function rebuild() {
  try {
    await api.rebuild()
    building.value = true
    progress.value = '启动中…'
  } catch (e) {
    ElMessage.warning(String(e))
  }
}
</script>
