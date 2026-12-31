# USN 门禁马拉松 · 事故案例归档

**时间跨度**：2025-12-30 ~ 2026-01-20（约 3 周，30+ 组实验）
**现象**：`FSCTL_QUERY/ENUM/CREATE_USN_JOURNAL` 在本机持续返回 err=1（ERROR_INVALID_FUNCTION），而 `fsutil` 同卷同刻成功；`FSCTL_READ_USN_JOURNAL` 始终可用。

## 终局结论

系统级 **USN 门禁按「控制码 + 调用方」动态判定**：

| 通道 | 状态 |
|---|---|
| READ_USN_JOURNAL | **始终开放**（两台机器实证） |
| QUERY / ENUM / CREATE | 动态拦截（err=1 掩盖真实语义） |
| fsutil.exe | 映像级豁免（改名复制仍成功，与签名/路径无关） |
| MFT 直枚举（route=mft） | 2026-01-20 起放行，建库 44.3s vs walk 457s |

## 被证伪的假设（每条都有对应实验脚本）

| 假设 | 证伪实验 | 见 experiments/ |
|---|---|---|
| 火绒 HIPS 拦截 | 信任区×3、总开关、托盘退出、**彻底卸载**——拦截依旧 | huorong-final.bat |
| Windows Defender | 实时保护开关、排除路径、洁净 VM（无第三方驱动）复现 | usn-diag.bat / matrix-ab.bat |
| 小米全家桶（MiServiceDaemon/netfilter2/XLWFP/VFS2） | 停驱 A/B；VFS2 因 STOP_PENDING 未停成但与拦截无相关 | mi-final-test.bat / vfs2-ab.bat |
| UCPD | fltmc detach 窗口期探针依旧 | ucpd-ab.bat |
| SeManageVolumePrivilege 未启用 | whoami /priv 实证「已启用」仍被拒；runner 镜像甚至无此特权 | read-verify.bat |
| WOW64 / 句柄参数 / 路径形态 / 中文路径 | x64 确认；6 组合参数矩阵；卷 GUID/目录句柄路由；%TEMP% 对照 | calibration/ |
| 按签名/映像名白名单 | 自签 Valid 证书仍拒；改名 fsutil.exe 仍拒 | calibration/ |
| 安全软件总论 | **GitHub 洁净房（无任何第三方驱动）逐字节复现** | logs/（workflow 上传） |

## 破案关键三步

1. **原始 NTSTATUS 直调**（ntdll `NtFsControlFile`）：0xC0000010 INVALID_DEVICE_REQUEST——拦截在内核路由层，非用户态 Hook（进程无注入模块佐证）
2. **rdbypass**：拿 fsutil 输出的 journal id 直调 READ → **成功**——通道分级首次实锤
3. **洁净房**：GitHub Actions windows-latest 复现全部症状 → 一切本机环境假设死刑，收敛到「平台级门禁」

## 产品影响

- **降级架构**（NFR-03）：ENUM 被拦 → walk 遍历兜底；QUERY 被拦 → fsutil 输出解析兜底（`monitor::query_journal_via_fsutil`）
- **门禁是动态的**：同机器不同会话结果不同——2026-01-20 双卷 `route=mft` 放行即实证；代码必须两条路线都健壮
- **发布前必做**（task-7）：EV 代码签名 + 主流安全厂商白名单申请（用户机器上的门禁策略不可假设）

## 目录说明

- `logs/` —— 7 份关键调查日志（fsutil 对照/参数矩阵/停驱实验/压测输出）
- `experiments/` —— 25 个实验脚本（A/B 终验、提权方案、READ 直调验证）+ Python 取证探针
- `calibration/` —— WFD 结构体偏移校准探针（**MSDN 文档 vs 实测差异**的取证工具：最终证实 size@32/name@48 与文档不符，中间两轮修复各对一半的教训在此）
- `junk/` —— 163 个一次性调试产物（minimal-run 系列、段探针 txt），保留备查

## 工程教训（沉淀于长期记忆）

1. **纸面布局必须真机验证**：WFD 偏移、pinyin API、LUID 结构、USN 门禁——四次「文档/推测」翻车
2. **偏移校准必须用已知值文件的完整 hex dump**，1 字节步进扫描会撞值误判（大小显示 TB/EB 反复三轮的根因）
3. **JS Number 2^53 精度**：u64 FRN 跨 JSON 必须字符串化（目录显示空 bug 的真凶）
4. **err=1 会掩盖真实语义**：拿原始 NTSTATUS（ntdll 直调）才能看穿路由层拒绝
