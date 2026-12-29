/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{vue,ts}'],
  // 关闭 preflight，避免与 Element Plus 基础样式冲突（el-button 背景被清空是已知坑）
  corePlugins: { preflight: false },
  theme: { extend: {} },
  plugins: []
}
