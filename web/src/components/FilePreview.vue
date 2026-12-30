<template>
  <div>
    <!-- 工具条 -->
    <div v-if="kind" class="flex items-center gap-2 mb-1.5">
      <span class="text-[11px] px-1.5 py-0.5 rounded bg-[#eef4fb] text-[#2b7cd9] font-medium">{{ kindLabel }}</span>
      <span class="text-[11px] text-[color:var(--ink-3)]">{{ fmtSize(file.size ?? 0) }}</span>
      <el-button v-if="state === 'ready' && kind === 'image'" class="ml-auto" size="small" text type="primary" @click="openViewer">全屏</el-button>
      <el-button v-else-if="state === 'ready' && kind" class="ml-auto" size="small" text type="primary" @click="big = true">全屏</el-button>
    </div>

    <!-- 加载 / 错误 -->
    <div v-if="state === 'loading'" class="h-36 rounded border border-dashed border-gray-300 flex items-center justify-center text-xs text-gray-400">
      <el-icon class="is-loading mr-1"><Loading /></el-icon> 加载中…
    </div>
    <div v-else-if="state === 'error'" class="h-36 rounded border border-dashed border-gray-300 flex items-center justify-center text-xs text-gray-400 px-3 text-center">
      {{ errMsg }}
    </div>

    <template v-else-if="state === 'ready'">
      <!-- 图片：缩略 + 点击全屏 -->
      <div v-if="kind === 'image'" class="relative h-36 rounded border border-gray-200 overflow-hidden fp-checker cursor-zoom-in" @click="openViewer">
        <img :src="assetUrl" class="w-full h-full object-contain pointer-events-none" alt="" @error="onImgError" />
        <div class="absolute right-1.5 bottom-1.5 text-[10px] px-1.5 py-0.5 rounded bg-black/45 text-white">点击全屏 · 滚轮缩放 · 拖动平移</div>
      </div>

      <!-- PDF：WebView2 内置查看器 -->
      <iframe v-else-if="kind === 'pdf'" :src="assetUrl" class="w-full h-64 rounded border border-gray-200 bg-white" />

      <!-- 文本 / 代码：CodeMirror 只读 -->
      <div v-else-if="kind === 'text'" class="fp-code h-64 rounded border border-gray-200 overflow-hidden">
        <Codemirror :model-value="text" :extensions="cmExts" />
      </div>

      <!-- 不支持的类型 -->
      <div v-else class="h-36 rounded border border-dashed border-gray-300 flex flex-col items-center justify-center gap-1 text-xs text-gray-400">
        <span>该类型暂不支持内置预览</span>
        <span class="text-[10px]">可点击「打开」用系统应用查看</span>
      </div>
    </template>

    <!-- 图片全屏查看器：缩放 / 旋转 / 平移 -->
    <teleport to="body">
      <div
        v-if="viewer"
        class="fp-viewer"
        @click.self="closeViewer"
        @wheel.prevent="onWheel"
        @pointerdown="onDown"
        @pointermove="onMove"
        @pointerup="onUp"
        @pointercancel="onUp"
        @dblclick="toggleZoom"
      >
        <img :src="assetUrl" class="fp-viewer-img" :style="viewerStyle" draggable="false" alt="" />
        <div class="fp-viewer-bar" @click.stop>
          <span class="text-white/80 text-xs truncate max-w-[40%]">{{ file.name }}</span>
          <div class="flex items-center gap-0.5">
            <el-button size="small" text @click="zoomBy(1 / 1.25)">缩小</el-button>
            <span class="text-white/80 text-xs w-12 text-center tabular-nums">{{ Math.round(zoom * 100) }}%</span>
            <el-button size="small" text @click="zoomBy(1.25)">放大</el-button>
            <el-button size="small" text @click="rot = (rot + 90) % 360">旋转</el-button>
            <el-button size="small" text @click="resetView">适应</el-button>
            <el-button size="small" text type="danger" @click="closeViewer">关闭</el-button>
          </div>
        </div>
      </div>
    </teleport>

    <!-- PDF / 文本全屏对话框 -->
    <el-dialog v-model="big" fullscreen append-to-body destroy-on-close :title="file.name" class="fp-dialog">
      <iframe v-if="kind === 'pdf'" :src="assetUrl" class="w-full h-full bg-white border-0" />
      <Codemirror v-else :model-value="text" :extensions="cmExts" class="h-full" />
    </el-dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { convertFileSrc } from '@tauri-apps/api/core'
import { Loading } from '@element-plus/icons-vue'
import { Codemirror } from 'vue-codemirror'
import { basicSetup } from 'codemirror'
import { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { javascript } from '@codemirror/lang-javascript'
import { html } from '@codemirror/lang-html'
import { css } from '@codemirror/lang-css'
import { json } from '@codemirror/lang-json'
import { python } from '@codemirror/lang-python'
import { rust } from '@codemirror/lang-rust'
import { java } from '@codemirror/lang-java'
import { markdown } from '@codemirror/lang-markdown'
import { sql } from '@codemirror/lang-sql'
import { xml } from '@codemirror/lang-xml'
import { yaml } from '@codemirror/lang-yaml'
import { cpp } from '@codemirror/lang-cpp'
import { go } from '@codemirror/lang-go'
import { vue as vueLang } from '@codemirror/lang-vue'

const props = defineProps<{ file: { name: string; path: string; size?: number } }>()

/* ---------- 类型识别 ---------- */
type Kind = 'image' | 'pdf' | 'text' | null
const IMAGE_EXTS = new Set(['png', 'jpg', 'jpeg', 'gif', 'bmp', 'webp', 'svg', 'ico', 'avif'])
const PDF_EXTS = new Set(['pdf'])
const TEXT_EXTS = new Set([
  'txt', 'md', 'markdown', 'log', 'csv', 'json',
  'js', 'mjs', 'cjs', 'jsx', 'ts', 'tsx', 'vue',
  'html', 'htm', 'css', 'scss', 'less',
  'py', 'rs', 'java', 'kt', 'c', 'h', 'cpp', 'hpp', 'cc', 'cxx', 'cs', 'go',
  'rb', 'php', 'sh', 'bat', 'cmd', 'ps1', 'psm1',
  'yml', 'yaml', 'toml', 'ini', 'cfg', 'conf', 'env', 'xml', 'sql',
  'gitignore', 'dockerfile', 'makefile', 'readme', 'license', 'lock',
  'props', 'properties', 'gradle', 'srt', 'lrc', 'reg', 'nfo',
])

const ext = computed(() => {
  const n = props.file.name || ''
  const i = n.lastIndexOf('.')
  return (i >= 0 ? n.slice(i + 1) : n).toLowerCase()
})
const kind = computed<Kind>(() => {
  const e = ext.value
  if (IMAGE_EXTS.has(e)) return 'image'
  if (PDF_EXTS.has(e)) return 'pdf'
  if (TEXT_EXTS.has(e)) return 'text'
  return null
})
const kindLabel = computed(() =>
  kind.value === 'image' ? '图片' : kind.value === 'pdf' ? 'PDF' : ext.value === 'txt' ? '文本' : ext.value.toUpperCase(),
)

function fmtSize(bytes: number): string {
  if (!bytes) return '—'
  const units = ['B', 'KB', 'MB', 'GB']
  let v = bytes
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`
}

/* ---------- 加载：asset 协议直读本地文件 ---------- */
const assetUrl = computed(() => (props.file.path ? convertFileSrc(props.file.path) : ''))
const state = ref<'idle' | 'loading' | 'ready' | 'error'>('idle')
const errMsg = ref('')
const text = ref('')

const TEXT_MAX = 8 * 1024 * 1024
const PREVIEW_MAX = 200 * 1024 * 1024

async function load() {
  text.value = ''
  errMsg.value = ''
  if (!kind.value) {
    state.value = 'ready' // 不支持的类型：直接展示提示块
    return
  }
  state.value = 'loading'
  try {
    const size = props.file.size ?? 0
    if (size > PREVIEW_MAX) throw new Error('文件过大（>200MB），暂不支持内置预览')
    if (kind.value === 'text') {
      if (size > TEXT_MAX) throw new Error('文本过大（>8MB），暂不支持内置预览')
      const res = await fetch(assetUrl.value)
      if (!res.ok) throw new Error('无法读取文件（路径不存在或无权限）')
      const buf = await res.arrayBuffer()
      if (hasNullByte(new Uint8Array(buf.slice(0, 4096)))) {
        state.value = 'error'
        errMsg.value = '二进制文件暂不支持内置预览'
        return
      }
      try {
        text.value = new TextDecoder('utf-8', { fatal: true }).decode(buf)
      } catch {
        text.value = new TextDecoder('gbk').decode(buf) // 中文 Windows 常见 GBK 编码兜底
      }
    } else {
      // 图片 / PDF：先确认可读（asset 协议 404 → 友好提示，而不是空白框）
      const res = await fetch(assetUrl.value)
      if (!res.ok) throw new Error('无法读取文件（路径不存在或无权限）')
    }
    state.value = 'ready'
  } catch (e) {
    state.value = 'error'
    errMsg.value = e instanceof Error ? e.message : String(e)
  }
}
function hasNullByte(bytes: Uint8Array): boolean {
  for (const b of bytes) if (b === 0) return true
  return false
}
function onImgError() {
  state.value = 'error'
  errMsg.value = '图片加载失败'
}
watch(() => props.file.path, load, { immediate: true })

/* ---------- CodeMirror：只读 + 按扩展名选语言 ---------- */
function langExt(e: string): any[] {
  switch (e) {
    case 'js': case 'mjs': case 'cjs': case 'jsx': return [javascript({ jsx: true })]
    case 'ts': case 'tsx': return [javascript({ typescript: true, jsx: true })]
    case 'vue': return [vueLang()]
    case 'html': case 'htm': return [html()]
    case 'css': case 'scss': case 'less': return [css()]
    case 'json': return [json()]
    case 'md': case 'markdown': return [markdown()]
    case 'py': return [python()]
    case 'rs': return [rust()]
    case 'java': case 'kt': return [java()]
    case 'c': case 'h': case 'cpp': case 'hpp': case 'cc': case 'cxx': case 'cs': return [cpp()]
    case 'go': return [go()]
    case 'sql': return [sql()]
    case 'xml': return [xml()]
    case 'yml': case 'yaml': return [yaml()]
    default: return []
  }
}
const cmExts = computed(() => [
  basicSetup,
  EditorView.lineWrapping,
  EditorState.readOnly.of(true),
  EditorView.editable.of(false),
  ...langExt(ext.value),
])

/* ---------- 图片全屏查看器：滚轮/按钮缩放、拖动平移、旋转 ---------- */
const viewer = ref(false)
const zoom = ref(1)
const rot = ref(0)
const tx = ref(0)
const ty = ref(0)
const big = ref(false)

function openViewer() {
  viewer.value = true
  resetView()
}
function closeViewer() {
  viewer.value = false
}
function resetView() {
  zoom.value = 1
  rot.value = 0
  tx.value = 0
  ty.value = 0
}
function zoomBy(f: number) {
  zoom.value = Math.min(10, Math.max(0.05, +(zoom.value * f).toFixed(4)))
}
function onWheel(e: WheelEvent) {
  zoomBy(e.deltaY < 0 ? 1.12 : 1 / 1.12)
}
function toggleZoom() {
  if (zoom.value !== 1 || tx.value || ty.value) resetView()
  else zoom.value = 2.5
}

let drag: { sx: number; sy: number; ox: number; oy: number } | null = null
function onDown(e: PointerEvent) {
  drag = { sx: e.clientX, sy: e.clientY, ox: tx.value, oy: ty.value }
  ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
}
function onMove(e: PointerEvent) {
  if (!drag) return
  tx.value = drag.ox + (e.clientX - drag.sx)
  ty.value = drag.oy + (e.clientY - drag.sy)
}
function onUp() {
  drag = null
}

const viewerStyle = computed(() => ({
  transform: `translate(${tx.value}px, ${ty.value}px) rotate(${rot.value}deg) scale(${zoom.value})`,
}))

function onKey(e: KeyboardEvent) {
  if (!viewer.value) return
  if (e.key === 'Escape') closeViewer()
  else if (e.key === '+' || e.key === '=') zoomBy(1.25)
  else if (e.key === '-') zoomBy(1 / 1.25)
  else if (e.key === '0') resetView()
}
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<style scoped>
.fp-checker {
  background-image:
    linear-gradient(45deg, #f3f4f6 25%, transparent 25%),
    linear-gradient(-45deg, #f3f4f6 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, #f3f4f6 75%),
    linear-gradient(-45deg, transparent 75%, #f3f4f6 75%);
  background-size: 16px 16px;
  background-position: 0 0, 0 8px, 8px -8px, -8px 0;
}
.fp-code :deep(.cm-editor) {
  height: 100%;
  font-size: 12px;
}
.fp-code :deep(.cm-scroller) {
  font-family: 'Cascadia Mono', Consolas, 'Courier New', monospace;
}
.fp-viewer {
  position: fixed;
  inset: 0;
  z-index: 2000;
  background: rgba(15, 18, 22, 0.92);
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: grab;
}
.fp-viewer-img {
  max-width: 92vw;
  max-height: 88vh;
  object-fit: contain;
  user-select: none;
  will-change: transform;
}
.fp-viewer-bar {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 16px;
  background: rgba(15, 18, 22, 0.65);
}
</style>

<style>
.fp-dialog .el-dialog__body {
  height: calc(100vh - 56px);
  padding: 0;
  overflow: hidden;
}
</style>
