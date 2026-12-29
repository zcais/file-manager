// 零依赖静态文件服务器：托管 web/ 全目录（prototype 交互原型 + visual 三方向视觉稿）
import { createServer } from 'http'
import { readFile } from 'fs/promises'
import { join, extname } from 'path'

const ROOT = join(process.cwd(), 'web')
const PORT = 8188
const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
}

createServer(async (req, res) => {
  try {
    let p = decodeURIComponent(req.url.split('?')[0])
    if (p === '/') p = '/prototype/原型-文件管理系统.html'
    const file = await readFile(join(ROOT, p))
    res.writeHead(200, { 'Content-Type': MIME[extname(p)] || 'application/octet-stream' })
    res.end(file)
  } catch {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' })
    res.end('Not Found')
  }
}).listen(PORT, '127.0.0.1', () => console.log(`静态服务就绪: http://127.0.0.1:${PORT}/（prototype + visual）`))
