---
id: DP-003
title: 自动下载开放获取 PDF，并在前端打开 PDF
status: in_progress
owner: workbuddy
branch: task/DP-003-pdf-download-viewer
claimed_at: 2026-12-18
priority: P1
area: backend/pdf frontend/paper
created: 2026-12-18
dependencies: []
---

# DP-003 自动下载开放获取 PDF 并在前端打开

## 目标

在合法开放获取的前提下，把查找到的 PDF 自动下载到本地私有目录，并让用户可以直接在 DailyPaper 前端打开本地 PDF；没有本地文件时仍可回退到原来的开放获取链接。

## 当前基线

- `src/dailypaper/pdf.py` 只通过 OpenAlex/Unpaywall 查询 `pdfUrl` / `oaUrl`，不下载文件。
- 收藏夹的 `FavoriteTools.vue` 根据 `pdfUrl` / `oaUrl` 显示外部链接，点击后离开应用。
- `PaperCard.vue` 目前只显示论文信息和评分/收藏，没有统一的本地 PDF 打开入口。
- 运行时目录 `runtime/` 已被 `.gitignore` 排除；读者数据库 `runtime/radar.db` 为本地私有。

## 建议范围

1. 后端新增 PDF 下载服务（可放在 `src/dailypaper/pdf.py` 或新模块）：仅接受 http/https 的开放获取 URL，限制大小、超时、重定向和并发；校验响应 `Content-Type` 与 `%PDF-` 文件头；先写临时文件再原子替换。
2. 下载文件默认保存到被忽略的 `runtime/pdfs/`（文件名使用安全的 paper id 或哈希，不能使用用户输入直接拼路径），并在 ORM 中记录来源 URL、下载时间、文件大小/状态等元数据；下载目录后续由 DP-005 支持配置和迁移。
3. 在 PDF 查询成功后按配置自动下载；设置页提供“自动下载开放获取 PDF”开关（默认行为待确认）。提供手动下载/重试接口，失败不写入永久否定缓存。
4. 后端提供本地 PDF 读取接口（例如 `GET /api/papers/{id}/pdf`，以 `FileResponse`/inline 方式返回），并处理文件不存在、非 PDF、路径越界等情况。
5. 前端在论文卡片/收藏工具中提供“打开 PDF”入口：有本地文件时在前端打开 PDF 查看器（独立页面或覆盖层均可），没有本地文件时回退到远程开放获取链接。
6. 前端查看器保持当前浅色、内容优先的 UI 语言；支持关闭/返回、在新窗口打开、下载和加载失败提示，桌面与约 390px 移动端均可用。
7. 更新 `README.md`、`docs/architecture.md` 和相关测试；下载文件、测试夹具和临时 PDF 不提交到仓库。

## 验收标准

- [ ] 查找开放获取 PDF 后，能够自动下载合法 PDF 到 `runtime/pdfs/`，重复触发不产生重复文件。
- [ ] 拒绝非 http/https、非 PDF 响应、超大文件、超时和失败重定向；失败不会破坏已有本地 PDF。
- [ ] 本地 PDF 接口可以正常打开，缺少文件时返回明确的 404/错误；论文 id 不能造成路径穿越。
- [ ] 前端可以在应用内打开本地 PDF，关闭/返回后仍保留原论文列表状态；无本地 PDF 时可打开远程 OA 链接。
- [ ] 前端不因 PDF 加载或下载状态改变论文排序/评分卡片位置。
- [ ] 测试使用 mock HTTP 响应覆盖成功、非 PDF、过大、超时、路径安全；Python 测试不访问外网。
- [ ] `npm run typecheck`、`npm run build`、Python 测试通过。

## 待确认

- “自动下载”默认开启还是由用户在设置中开启。
- PDF 查看器采用独立路由（如 `/pdf/:paperId`）还是覆盖层；如需新增路由，保持现有页签不变。
- 本地 PDF 是否需要提供手动清理/删除入口，以及是否随收藏状态保留。
- 是否仅下载 OpenAlex/Unpaywall 标记为开放获取的 PDF，还是也允许用户手动提供合法 URL。
