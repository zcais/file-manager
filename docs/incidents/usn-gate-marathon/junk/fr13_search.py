# -*- coding: utf-8 -*-
"""FR-13 批量操作：SearchView 多选列 + 工具条 + 批量删除 + CSV 导出"""
import io, sys
sys.stdout.reconfigure(encoding='utf-8')

p = r'D:\文件管理系统\web\src\views\SearchView.vue'
s = io.open(p, encoding='utf-8', newline='').read()
crlf = '\r\n' in s
n = s.replace('\r\n', '\n')

def rep(tag, old, new):
    global n
    c = n.count(old)
    assert c == 1, 'anchor %d [%s]' % (c, tag)
    n = n.replace(old, new, 1)
    print('applied [%s]' % tag)

# 1. 表格加多选列（type=selection）
rep('t1',
'''    <el-table v-loading="loading" :data="filteredRows" size="small" class="flex-1 search-table" highlight-current-row @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
''',
'''    <el-table v-loading="loading" :data="filteredRows" size="small" class="flex-1 search-table" highlight-current-row @selection-change="onSelChange" @row-click="onRow" @row-contextmenu="onRowCtx" @contextmenu.prevent>
      <el-table-column type="selection" width="36" />
''')

# 2. script：状态与批量逻辑（插在 extFilter ref 后）
rep('t2',
"""const extFilter = ref('')
""",
"""const extFilter = ref('')
// FR-13 批量操作
const selected = ref<Hit[]>([])
const tableRef = ref()
const batchRunning = ref(false)
function onSelChange(rows: Hit[]) {
  selected.value = rows
}
async function batchDelete() {
  if (!selected.value.length || batchRunning.value) return
  const paths = selected.value.map((r) => r.path).filter(Boolean) as string[]
  if (!paths.length) {
    ElMessage.warning('选中项缺少路径（索引未就绪），无法删除')
    return
  }
  try {
    await ElMessageBox.confirm(
      `确定将选中的 ${paths.length} 项移入回收站？\\n（目录将连同其内容一起删除）`,
      '批量删除确认',
      { confirmButtonText: `移入回收站（${paths.length} 项）`, cancelButtonText: '取消', type: 'warning' },
    )
  } catch {
    return
  }
  batchRunning.value = true
  let ok = 0
  let fail = 0
  try {
    for (const r of [...selected.value]) {
      if (!r.path) continue
      try {
        await api.deleteToTrash(r.path, r.frn, r.is_dir)
        ok++
        rows.value = rows.value.filter((x) => x.frn !== r.frn)
      } catch {
        fail++
      }
      total.value = Math.max(0, total.value - 1)
    }
    if (fail) ElMessage.warning(`完成：${ok} 成功 / ${fail} 失败`)
    else ElMessage.success(`已移入回收站 ${ok} 项`)
  } finally {
    batchRunning.value = false
    selected.value = []
  }
}
function exportCsv() {
  const data = filteredRows.value
  if (!data.length) {
    ElMessage.warning('当前无结果可导出')
    return
  }
  const head = 'name,path,size,mtime,is_dir\\n'
  const body = data
    .map((r) => {
      const path = r.path ? '"' + r.path.replace(/"/g, '""') + '"' : '""'
      return `"${r.name.replace(/"/g, '""')}",${path},${r.size ?? 0},${r.mtime ?? 0},${r.is_dir ? 1 : 0}`
    })
    .join('\\n')
  // BOM：Excel 直接打开不乱码
  const blob = new Blob(['\\ufeff' + head + body], { type: 'text/csv;charset=utf-8' })
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob)
  a.download = `search-export-${new Date().toISOString().slice(0, 19).replace(/[T:]/g, '-')}.csv`
  a.click()
  URL.revokeObjectURL(a.href)
  ElMessage.success(`已导出 ${data.length} 行`)
}
""")

# 3. imports 补 ElMessageBox + tableRef 绑定
rep('t3',
"""import { ElMessage } from 'element-plus'""",
"""import { ElMessage, ElMessageBox } from 'element-plus'""")

# 4. 工具条：插在表格之前（过滤栏之后——找过滤栏结尾的模板锚点）
# 现有模板里 filteredRows 表格上方是过滤区，用 el-table 前插入
rep('t4',
'''      <el-table-column type="selection" width="36" />
''',
'''      <el-table-column type="selection" width="36" />
''')
# 工具条放在模板里：检索结果头部（找「命中」或结果计数区）
i = n.find('命中')
print('命中 at', i)

out = n.replace('\n', '\r\n') if crlf else n
io.open(p, 'w', encoding='utf-8', newline='').write(out)
print('done, crlf =', crlf)
