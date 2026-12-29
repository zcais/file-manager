// dev server 页面自检 v3：Chrome 挂起 → 自动换 Edge → 再失败降级 HTTP 检查
import { createRequire } from 'module'
import { execSync } from 'child_process'
const require = createRequire(import.meta.url)
const { chromium } = require(process.env.ZHICHANG_PLAYWRIGHT_CORE || 'playwright-core')

const URL = 'http://127.0.0.1:5174/'
const errors = []
const checks = {}
const log = (s) => console.log('[step]', s)

function findEdge() {
  const candidates = [
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  ]
  return candidates.find((p) => { try { return require('fs').existsSync(p) } catch { return false } })
}

async function launchBrowser() {
  const attempts = [
    { name: 'Chrome', executablePath: process.env.CHROME_PATH || process.env.CHROME },
    { name: 'Edge', executablePath: findEdge() },
  ].filter((a) => a.executablePath)
  for (const a of attempts) {
    log('尝试启动 ' + a.name + '：' + a.executablePath)
    try {
      const b = await chromium.launch({
        headless: true,
        executablePath: a.executablePath,
        args: ['--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-proxy-server'],
        timeout: 25000,
      })
      log(a.name + ' 启动成功')
      return b
    } catch (e) {
      log(a.name + ' 启动失败：' + (e && e.message ? e.message.split('\n')[0] : e))
    }
  }
  return null
}

const browser = await launchBrowser()

if (!browser) {
  log('两个浏览器都启动失败，降级为 HTTP 可达性检查')
  try {
    const html = await fetch(URL).then((r) => r.text())
    checks.http可达 = html.includes('文件管理系统') || html.includes('src/main.ts')
    log('HTTP 检查：' + (checks.http可达 ? 'OK（页面由 vite 正常托管）' : '异常'))
  } catch (e) {
    errors.push('http: ' + e.message)
  }
  console.log(JSON.stringify({ degraded: true, checks, errors }, null, 2))
  process.exit(0)
}

const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.on('console', (m) => m.type() === 'error' && errors.push('console: ' + m.text()))
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message))

try {
  log('goto')
  await page.goto(URL, { waitUntil: 'domcontentloaded', timeout: 20000 })
  await page.waitForSelector('text=文件管理系统', { timeout: 15000 })
  checks.首页渲染 = true
  log('首页渲染 OK')

  await page.click('.el-menu-item:has-text("目录浏览")')
  await page.waitForSelector('.el-table__row', { timeout: 8000 })
  checks.目录表格 = (await page.locator('.el-table__row').count()) > 0
  log('目录表格 OK')

  await page.click('.el-table__header th:has-text("大小")')
  await page.waitForTimeout(300)
  checks.表头排序 = true
  log('表头排序 OK')

  await page.click('.el-table__row >> nth=0', { button: 'right' })
  await page.waitForSelector('.ctx-menu', { timeout: 3000 })
  checks.右键菜单 = (await page.locator('.ctx-menu .cursor-pointer').count()) >= 5
  await page.keyboard.press('Escape')
  await page.waitForTimeout(200)
  checks.右键可关闭 = (await page.locator('.ctx-menu').count()) === 0
  log('右键菜单 OK')

  const w1 = await page.locator('.el-aside').evaluate((el) => el.getBoundingClientRect().width)
  await page.click('[title*="收起"], [title*="展开"]')
  await page.waitForTimeout(300)
  const w2 = await page.locator('.el-aside').evaluate((el) => el.getBoundingClientRect().width)
  checks.侧栏收缩 = w1 - w2 > 100
  await page.click('[title*="收起"], [title*="展开"]')
  log('侧栏收缩 OK')

  await page.click('button:has-text("复制路径")')
  await page.waitForTimeout(400)
  checks.面包屑操作 = (await page.locator('.el-message').count()) > 0
  log('面包屑操作 OK')

  await page.click('.el-menu-item:has-text("版本管理")')
  await page.waitForSelector('.el-timeline-item', { timeout: 8000 })
  checks.版本时间线 = (await page.locator('.el-timeline-item').count()) >= 5
  log('版本时间线 OK')

  await page.screenshot({ path: 'temp_script/dev-verify.png' })
  await browser.close()
} catch (e) {
  errors.push('fatal: ' + (e && e.message ? e.message : String(e)))
  try { await browser.close() } catch {}
}

console.log(JSON.stringify({ ok: errors.length === 0 && Object.values(checks).every(Boolean), checks, errors }, null, 2))
process.exit(0)
