// 原型模拟数据：对应千万级真实索引的抽样呈现
export interface FileHit {
  frn: string
  name: string
  path: string
  ext: string
  sizeMB: number
  mtime: string
  links: number
  group?: string
  source?: string
  tag?: string
}

export interface VersionItem {
  frn: string
  label: string
  path: string
  sizeMB: number
  time: string
  source: string
  hash: string
  latest?: boolean
  current?: boolean
  snapMode?: '硬链接' | '复制' | '未入库'
}

export const volumes = [
  { letter: 'C:', label: '系统', usnOk: true },
  { letter: 'D:', label: '工作盘', usnOk: true },
  { letter: 'E:', label: '资料盘', usnOk: false }
]

export const mockSearch = (q: string): FileHit[] => [
  {
    frn: '1A2B-00F3',
    name: '2025年产品规划报告.docx',
    path: 'D:\\工作\\产品\\2025年产品规划报告.docx',
    ext: 'docx',
    sizeMB: 4.2,
    mtime: '2025-06-20 14:32',
    links: 1,
    group: '产品规划报告 · 8 个版本',
    source: '微信接收',
    tag: '重点'
  },
  {
    frn: '1A2B-1107',
    name: '产品规划报告-v3(1).docx',
    path: 'C:\\Users\\me\\Documents\\WeChat Files\\FileStorage\\File\\2025-06\\产品规划报告-v3(1).docx',
    ext: 'docx',
    sizeMB: 3.9,
    mtime: '2025-06-18 09:15',
    links: 3,
    group: '产品规划报告 · 8 个版本',
    source: '微信接收'
  },
  {
    frn: '5C6D-8E21',
    name: '市场分析报告-final.pdf',
    path: 'D:\\工作\\市场\\市场分析报告-final.pdf',
    ext: 'pdf',
    sizeMB: 12.6,
    mtime: '2025-05-30 17:48',
    links: 1,
    source: '本机'
  },
  {
    frn: '5C6D-9A02',
    name: '测试报告-2025Q2.html',
    path: 'D:\\工作\\测试\\测试报告-2025Q2.html',
    ext: 'html',
    sizeMB: 1.1,
    mtime: '2025-06-01 10:02',
    links: 2,
    source: '钉钉接收'
  }
]

export const versionsOfReport: VersionItem[] = [
  { frn: '1A2B-1107', label: 'v1', path: '微信接收目录\\2025-04\\产品规划报告.docx', sizeMB: 2.1, time: '2025-04-12 10:20', source: '微信 · 张三', hash: '8af3…c2', latest: false, snapMode: '硬链接' },
  { frn: '1A2B-2210', label: 'v2', path: '微信接收目录\\2025-05\\产品规划报告(1).docx', sizeMB: 3.4, time: '2025-05-08 16:44', source: '微信 · 张三', hash: 'b19e…07', latest: false, snapMode: '硬链接' },
  { frn: '1A2B-3A55', label: 'v3', path: '微信接收目录\\2025-06\\产品规划报告-v3(1).docx', sizeMB: 3.9, time: '2025-06-18 09:15', source: '微信 · 李四', hash: 'c47d…9a', latest: false, snapMode: '硬链接' },
  { frn: '1A2B-00F3', label: 'v4', path: 'D:\\工作\\产品\\2025年产品规划报告.docx', sizeMB: 4.2, time: '2025-06-20 14:32', source: '本机编辑', hash: 'd902…4f', latest: true, current: true, snapMode: '复制' },
  { frn: '1A2B-0C18', label: '副本', path: 'E:\\备份\\产品\\2025年产品规划报告.docx', sizeMB: 4.2, time: '2025-06-20 15:07', source: '手工备份', hash: 'd902…4f', snapMode: '未入库' }
]

export interface BrowseNode {
  label: string
  kind: 'folder' | 'file'
  size?: string
  items?: number
  time?: string
}

export const browseChildren: BrowseNode[] = [
  { label: '产品', kind: 'folder', items: 1284, time: '2025-06-20 14:32' },
  { label: '市场', kind: 'folder', items: 892, time: '2025-05-30 17:48' },
  { label: '测试', kind: 'folder', items: 2310, time: '2025-06-01 10:02' },
  { label: '人事', kind: 'folder', items: 156, time: '2025-03-11 09:30' },
  { label: '2025年产品规划报告.docx', kind: 'file', size: '4.2 MB', time: '2025-06-20 14:32' },
  { label: '市场分析报告-final.pdf', kind: 'file', size: '12.6 MB', time: '2025-05-30 17:48' },
  { label: '部门预算表.xlsx', kind: 'file', size: '820 KB', time: '2025-02-14 11:05' },
  { label: ' 会议纪要.docx', kind: 'file', size: '96 KB', time: '2025-06-19 15:40' }
]

export interface DupGroup {
  id: string
  hash: string
  sizeMB: number
  count: number
  wasteMB: number
  paths: string[]
  volume: string
}

export const dupGroups: DupGroup[] = [
  {
    id: 'G-001',
    hash: 'd902…4f',
    sizeMB: 4.2,
    count: 3,
    wasteMB: 8.4,
    paths: ['D:\\工作\\产品\\2025年产品规划报告.docx', 'E:\\备份\\产品\\2025年产品规划报告.docx', 'C:\\Users\\me\\Desktop\\2025年产品规划报告.docx'],
    volume: '跨 C/D/E 卷'
  },
  {
    id: 'G-002',
    hash: '77aa…31',
    sizeMB: 12.6,
    count: 5,
    wasteMB: 50.4,
    paths: ['微信接收目录\\2025-03\\市场分析报告.pdf', '微信接收目录\\2025-04\\市场分析报告(1).pdf', '微信接收目录\\2025-05\\市场分析报告-final.pdf', 'D:\\工作\\市场\\市场分析报告-final.pdf', 'E:\\备份\\市场\\市场分析报告-final.pdf'],
    volume: '跨 D/E 卷'
  },
  {
    id: 'G-003',
    hash: '3bce…88',
    sizeMB: 156.8,
    count: 2,
    wasteMB: 156.8,
    paths: ['D:\\VM\\win11-dev.vhdx', 'E:\\虚拟机备份\\win11-dev.vhdx'],
    volume: '跨 D/E 卷'
  }
]

export interface TaskItem {
  name: string
  state: 'running' | 'done' | 'paused'
  progress: number
  detail: string
}

export const initialTasks: TaskItem[] = [
  { name: '全量索引 · E: 资料盘', state: 'running', progress: 62, detail: '已枚举 3,214,882 / 5,102,339 项 · 内存 702MB' },
  { name: '快速哈希 · 版本聚类', state: 'running', progress: 28, detail: '队列 12,044 · 已完成 3,366' },
  { name: '昨日增量回放 · D:', state: 'done', progress: 100, detail: '游标 0x1A2B…F3 · 补齐 142 条变更 · 用时 4.1s' }
]
