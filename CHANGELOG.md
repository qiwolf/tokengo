# 更新日志 / Changelog

## v0.34.0-qiwolf.45 — 模型管理交互优化、排序弹窗与网络防抖

2026-12-29，优化「模型与路由」及全站弹窗交互体验，新增紧凑模型拖动排序弹窗与批量保存排序接口，并为面板 `GET` 请求增加瞬时断连重试。数据库继续使用 schema 52。[版本说明](docs/releases/v0.34.0-qiwolf.45.md)

- 模型参数触发器移至模型名后方行内 `ⓘ` 图标（悬停显示、移开关闭、点击固定、点击空白关闭），弹窗精简为 5 项核心参数（上下文窗口、最大输入、最大输出、推理档位、调用协议）。
- 列表列头改为「模型启停」，按钮改为明确的「停用」/「启用」动作；修复全站 `.pick` / `.account-check` 勾选控件样式与高度对齐问题。
- 全站所有弹窗与详情抽屉统一支持点击外部遮罩收起（保留忙碌态与未保存拦截及 `Esc` 关闭）。
- 新增紧凑「调整模型顺序」弹窗（支持按分类切换、拖动排序与 `↑`/`↓` 微调，确认保存后刷新主列表并切至「按顺序」）及后端批量保存接口 `PUT /api/model-order`。
- 面板幂等 `GET` 请求遇到瞬时 `Failed to fetch` 时延迟 350ms 自动重试 1 次，并为主列表 5 秒后台轮询增加防抖，消除间歇性红条提示。

## v0.34.0-qiwolf.44 — Atelier Signal 控制台视觉焕新

2026-12-29，上线「Atelier Signal（智汇光栅）」控制台双主题视觉体系（温润暖瓷浅色 + 深曜石墨深色），并在生产容器完成实时验收。数据库继续使用 schema 52。[版本说明](docs/releases/v0.34.0-qiwolf.44.md)

- 浅色模式改用暖瓷画布（`#F6F5F1`）配钴蓝/琥珀微弱环境漫射光与双层卡片阴影；深色模式改用深曜石墨（`#0D1017`）配微弱内高光。
- 引入电光钴蓝主色 + 暖琥珀活力色双核心强调色，同步升级用量看板柱图输出色、总览 KPI 顶部色条与 28px 粗体等宽数字。
- 升级侧边栏渐变棱镜品牌标、左侧激活指示条、毛玻璃顶栏与弹窗背景模糊，沿用 v0.34.0-qiwolf.43 的统一控件高度与分级弹窗规范。

## v0.34.0-qiwolf.43 — 安全加固、读写解耦与面板交互修复

2026-12-29，基于审计修复后端安全与稳定性问题，解耦高频读查询锁竞争，并统一控制台弹窗尺寸、按钮规范与页面跳转逻辑。数据库继续使用 schema 52。[版本说明](docs/releases/v0.34.0-qiwolf.43.md)

- 修复 `LoginGate` 全局计数在异常用户名洪泛时误锁合法账号的问题；支持可选 `TOKENGO_TRUSTED_PROXIES` 可信代理来源 IP 校验。
- 为非流式上游响应正文与探活读取增加上限保护（默认 64 MiB / 1 MiB），防范低内存容器 OOM；补齐全站 HTTP 安全响应头与主密钥原子 `0600` 创建；脱敏数据库与加密 500 内部错误。
- 新增 `routes::read_db` 独立只读 WAL 快照卸载 `admin`/`billing`/`account_overview` 高频读查询，减轻 Tokio 工作线程与共享写锁竞争。
- 消除前端 WASM 多处 `.lock().unwrap()` / `Option::unwrap()` 潜在崩溃；新增可访问非阻塞 `ConfirmDialog`；统一弹窗分级尺寸、防底层滚动穿透、桌面 36px / 表格 30px 按钮高度与底部按钮顺序；修复 `Escape` 焦点劫持与跨页滚动/历史栈问题。

## v0.34.0-qiwolf.42 — 网关、计费和管理面板

2026-12-24，服务端与 Web 已部署源码 `aa98f05`，主分支 CI 通过。切换时 1 次新请求收到 503，后续仍观察到间歇性 Responses 502。[生产验收记录](docs/acceptance/2026-12-24-qiwolf42-production/README.md)。

- 图片来源快照失败时释放数据库锁，结算文件同步移出共享数据库临界区，保留持久化重放。
- 取消模型跨请求冷却，保留账号与授权故障处理。区分同渠道换 Key 和虚拟模型换目标，保留真实上游错误，避免提前重试长限流。
- 检查向量批次与重排下标。已输出的流若被截断，读取端收到错误，网关不重发已输出内容。
- 修复自动策略覆盖、接入草稿串写、密钥清空、日期切换重试和价格列表分页。诊断按尝试计数，正常请求仍按请求 ID 去重。
- 数据库继续使用 schema 52。[版本说明](docs/releases/v0.34.0-qiwolf.42.md)

## v0.34.0-qiwolf.41 — 已正式发行

北京时间 2026-12-09 21:09:46 正式发行。源码 `1ba3d4e5a26f`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](docs/acceptance/2026-12-09-qiwolf41-release/README.md)。

- 修复 KEY 限流无法清空或调回的问题。RPM、TPM 和最大并发留空时继承账号与父 KEY 上限，编辑限流时保留未改动的模型与渠道授权。
- 渠道参数探测保存前复核管理员会话与渠道配置，会话失效时保留已有结果。
- 数据库继续使用 schema 52。

[版本说明](docs/releases/v0.34.0-qiwolf.41.md) · [验收状态](docs/acceptance-status.md)。

## v0.34.0-qiwolf.40 — 已正式发行

北京时间 2026-12-09 19:30:12 正式发行。源码 `ea7a5382cfaf`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](docs/acceptance/2026-12-09-qiwolf40-release/README.md)。

- 用户可在账号授权内增减名下 KEY 的模型，包括管理员代建、管理员编辑过和委派的 KEY。
- 自建 OpenAI 兼容图像上游可按渠道启用文生图或编辑，支持模型映射和独立请求超时。
- 数据库 schema 升至 52。升级保留现有 KEY 及其模型配置。

[版本说明](docs/releases/v0.34.0-qiwolf.40.md) · [验收状态](docs/acceptance-status.md)。

## v0.34.0-qiwolf.39 — 已正式发行

北京时间 2026-12-09 10:04:07 正式发行。源码 `cbcffbd1cb84`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](docs/acceptance/2026-12-09-qiwolf39-release/README.md)。

- 新增 `POST /v1/images/edits`，通过千问 Token Plan 的 `qwen-image-3.0-pro` 使用 1–3 张参考图编辑图片。
- 文生图和图像编辑均支持单张 1024×1024 或 2048×2048 输出。计价选项 API 列出已配置的自动结算模式和尺寸。
- 按上游实际报告的输入、输出张数结算。一次调用在账本中保留一笔扣费及各项用量和费率明细。

[版本说明](docs/releases/v0.34.0-qiwolf.39.md) · [调用和计价](docs/maintenance/qwen-image-editing/README.md)。

## v0.34.0-qiwolf.38 — 已正式发行

北京时间 2026-12-09 01:06:00 正式发行。源码 `1c54810880cb`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](docs/acceptance/2026-12-09-qiwolf38-release/README.md)。

- 新增 `POST /v1/images/generations`。通过千问 Token Plan 的 `qwen-image-3.0-pro` 生成单张 1024×1024 图片，返回图片 URL。
- 渠道配置每张单价后，按供应方报告的 1K 输出数量结算。`GET /api/pricing/options` 返回对应的自动结算范围。

[版本说明](docs/releases/v0.34.0-qiwolf.38.md) · [验收状态](docs/acceptance-status.md)

## v0.34.0-qiwolf.37 — CI 未通过

新增生图路由后，旧测试仍期望该路径返回 404。发行流程未发布此构建。[失败的主分支 CI](https://github.com/qiwolf/tokengo/actions/runs/48107236518)。

## v0.34.0-qiwolf.36 — 已正式发行

合并.35之后的20个提交：Responses流式完成态自定义工具调用识别；按原生协议探测图片输入及Key模型“能看图”独立设置；千问新端点自动匹配、上下文与输出联动；用户/管理员参数面板、首屏入口与授权API元数据；泛化任务参数、来源差异及嵌套目录上下文解析。数据库schema50→51，新增人工关闭视觉标记。

北京时间2026-12-01 01:18:01正式发行，源码`4c9eee68a600`、schema51。main CI为Rust1840通过/0失败/15忽略、Python13、WASM及5项规模门禁；九附件与隔离原生、合成50→51、离线/匿名容器验收通过。[完整收据](docs/acceptance/2026-12-01-qiwolf36-release/README.md)。标签及包内文档保留构建快照，真实供应方和旧客户端的未验收范围保持明确。

## 2026-11-30 全渠道模型参数覆盖

本轮补充按任务与协议区分的参数适用性、来源声明和目录嵌套字段解析。现场基线为29个启用渠道、32个路由模型、96条规格；千问之外的未知参数仍需逐项核实，非文本任务不能统一显示为Chat参数未知。价格页的用量参考不作为输入或输出硬上限。

已部署运行补丁`a30f852a81f2`，schema51；build-test同步源码后完成构建与必要回归，日志和Linux/WASM制品已取回Mac。普通用户21模型的API/页面元数据一致；桌面1440与手机宽度390的20项参数场景通过，后续人工/声明上下文差异另6项通过；29项公网资源摘要与制品一致。渠道、映射、推理配置及凭据等11组配置摘要和andy账号授权保留，临时用户68—71及Key159—162已停用且无推理。 本节不继承此前真实模型推理/容量验收。官方文档、账户目录、匿名目录与运行时证据的边界见[专项记录](docs/maintenance/model-parameter-coverage-20261130/README.md)，交付状态见[发布记录](docs/releases/main-2026-11-30-model-parameter-coverage.md)。

## 2026-11-30 模型参数首屏入口修正

普通用户参数区移至连续明细前，提供首屏折叠区与直达按钮；管理员模型页补齐ⓘ。同21模型授权、100行合成账本下两宽度位置稳定，管理员6场景通过，已部署。原空账号验收遗漏与知识提交失败原因见[专项记录](docs/maintenance/user-model-parameters-visibility-20261130/README.md)。

## 2026-11-30 用户模型参数与客户端 API

普通用户授权模型新增可悬浮/点击的参数入口；`/v1/models.model_parameters`与个人目录共用按授权候选汇总的参数，保留未知、模式与计数语义。必要回归、构建及普通用户API/6个页面场景、29个公网资源核对通过，已部署。生产验收见[专项记录](docs/maintenance/user-model-parameters-20261130/README.md)。

## 2026-11-30 千问上下文与输出联动

补齐官方1M标称上下文、分模式输入与输出参数上界、保守总预留及原生控制优先级；保留来源与人工覆盖，不以价格参考值冒充能力。必要回归和Linux/WASM构建通过，已部署；最终11次来源请求、配置读回与页面检查通过，生产验收见[专项记录](docs/maintenance/qwen-context-output-20261130/README.md)。

## 2026-11-30 千问新入口参数自动匹配运行补丁

精确识别千问官方新域名，为已知Chat型号补充有出处的推理档位，保留目录与人工配置优先级；Qwen4独立预算语义。build-test回归和Linux/WASM构建通过，现网配置、页面及12次合成调用验收通过，详见[专项记录](docs/maintenance/qwen-auto-parameters-20261130/README.md)。未宣称图像生成、语音识别或未测账号调用已支持。

## v0.34.0-qiwolf.35 — 已正式发行（2026-11-20）

- 用量账本按趋势图与模型列表的实际高度决定默认折叠。用户可查看其余模型，再恢复折叠。
- 管理员新建或编辑 API Key 时，按用户已保存的模型授权筛选候选。超出当前候选范围的已有显式授权可单独撤销。

GitHub 于北京时间 01:46:53 公开本版。同提交主分支 CI 和发行工作流通过，九项公开附件通过摘要核对。[版本说明](docs/releases/v0.34.0-qiwolf.35.md) · [发行收据](docs/acceptance/2026-11-20-qiwolf35-release/README.md)

## v0.34.0-qiwolf.34 — 已正式发行（2026-11-18）

支持维护 96 条官方模型规格和明确的中转差异。添加渠道模型时自动带入规格，客户端可通过 `/v1/models` 读取。模型价格只编辑单价和单位，用量参考值从渠道模型带入。为连续配置多个上游增加独立映射弹窗，并为来源设置增加原生 Responses 勾选与合法的探测参数。

GitHub 于北京时间 23:15:46 公开本版。九项附件与原生包、旧库升级、公开 WebAssembly、离线容器及匿名 OCI 镜像独立验收通过。237 已完成迁移、界面保存读回、配置保留和 DSH 实际工具调用核验。[.34 版本说明](docs/releases/v0.34.0-qiwolf.34.md) · [.34 发行收据](docs/acceptance/2026-11-18-qiwolf34-release/README.md) · [237 实测收据](docs/acceptance/2026-11-18-model-specifications-deploy237/README.md)

2026-11-14 列表交互更新：四处游标列表改为向下连续加载、固定图标回到最新及错误图标重试，见[验证与上线记录](docs/maintenance/infinite-scroll-20261114/README.md)。

## v0.34.0-qiwolf.33 — 已正式发行（2026-11-14）

普通用户 Key 独立入口及离页异步取消，程序版本同步更新。[版本说明](docs/releases/v0.34.0-qiwolf.33.md)、[发行收据](docs/acceptance/2026-11-14-qiwolf33-release/README.md)。精确源码390c9ad的main CI通过Rust1779/0/15、Python13与WASM；九附件digest、828包内文档及原生/容器/公开WASM76项验收通过。历史专项回归分开引用，未新增供应商真实模型测试或生产部署。

## 2026-11-14 普通用户 Key 管理独立入口

恢复左侧“API Key”、`#keys` 直达和“我的空间”页头入口，不再被图表/明细挤到下方或依赖用量请求成功。离页取消 Key/统计异步任务，避免旧响应触发前端异常。build-test226项、真实WASM68项与3个延迟回归通过；已上线，原Key与账目保留。详见[修复与上线记录](docs/maintenance/personal-key-entry-20261114/README.md)。.32正式标签与附件保持不变。

## v0.34.0-qiwolf.32 — 已正式发行（2026-11-14）

新增范围及逐阶段证据见[版本说明](docs/releases/v0.34.0-qiwolf.32.md)。涵盖 qiwolf.31 之后的用量看板/人民币与统计修正、模型用途计价、价格版本生命周期、来源模型上限发现、取消本地金额门槛与会话锁源、手机布局；同时纳入来源参数双版本 CAS、同来源身份保护、已保存凭据参数直达与有限流式结构诊断，见[运行补丁审计](docs/maintenance/qiwolf32-release-20261114/runtime-patch-audit.md)。精确源码 `4ab9085fcb758038d3a02c6de031dec4e659b612` 的 [main CI](https://github.com/qiwolf/tokengo/actions/runs/43556308521) 通过 Rust1778通过/0失败/15忽略、Python13、WASM 及五项显式规模门禁（重叠不累加）；[发行流程](https://github.com/qiwolf/tokengo/actions/runs/43557334653) 成功，[正式 Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.32) 于 2026-11-14 04:50:41 UTC 公开九项资产并完成独立验收。

匿名九资产官方 size/digest、全部 813 份 tag 文档与 schema47/SQL43–47、原生 CLI/WASM 与 Key 重启、离线与匿名 GHCR 同镜像及容器重启/重建检查通过。Compose 仅 config；公开 QA 未重做浏览器交互、未调用真实模型或部署生产，此前浏览器 168 项检查单列。标签/包内文档为准备快照，最终状态后补于 main 与 Release 正文，不移动标签。详见[发行收据](docs/acceptance/2026-11-14-qiwolf32-release/README.md)。

以下日期条目保留各阶段事实；其中旧金额预占、estimated 扣款/overrun 冻结、会话 pin/用户 Key 粘性规则已由 2026-11-14 新合同替代，不再是当前运行要求。

发行前修复用量分页与完整图表耦合：恢复轻分页接口，完整统计独立读取；翻页不重算，真实筛选或刷新才更新。文件库使用独立只读快照，防止长分析阻塞主连接；统计数据、权限和未知值保持原口径。分页原性能标准不变，完整分析耗时另行记录。

管理统计减少同一扫描的重复分组查找，原 50 万条大时间窗检查通过，保留 SQL 投影、NULL、排序和溢出语义；状态不跨请求，不参与模型选源。[本轮发行验证](docs/acceptance/2026-11-14-qiwolf32-release/README.md)保留初轮失败与分阶段修正。

## 2026-11-14 手机价格与菜单

修复手机价格字段/按钮裁切及滚动后菜单离开视口。实际 WASM 在 Chromium/WebKit 的 20 场景 88 项检查通过，生产资源已读回；真实 iPhone Safari 操作未覆盖。见[收据](docs/maintenance/mobile-layout-20261114/README.md)。

## 2026-11-14 取消本地预算门限与会话锁源

调用不再受本地金额限额、预占不足或超估算冻结拦截，保留实际用量与费用记录。选源按当前配置及可用性，不按会话、历史active或Key affinity固定；配置变更对下一次调用生效。见[验收收据](docs/maintenance/no-local-budget-20261114/README.md)。

## 2026-11-14 来源容量探测与管理员调整

来源参数及Token价格表单按同来源模型目录自动补齐上限，显示出处与时间；管理员可调整并重新探测，未知保持未知。已有配置逐项核对，DeepSeek来源及价格按供应方声明对齐，保留128000客户端请求与历史费率。见[验收收据](docs/maintenance/model-limits-discovery-20261114/README.md)。

## 2026-11-14 模型价格管理

三类价格支持修改、停用/启用与删除归档，历史价格和账目保留。build-test服务端676、Web216、真实WASM交互44项通过；生产状态见[收据](docs/maintenance/price-lifecycle-20261114/README.md)。

## 2026-11-14 修正：长输入预占与来源容量 fallback

长JSON不再按字节上界直接判定模型token超窗；本地容量不足继续适配后续来源，当时保留真实上游400与会话pin规则；会话pin门槛随后已由本地预算/锁源取消补丁替代。见[收据](docs/maintenance/billing-reservation-fallback-20261114/README.md)。

## 2026-11-13 后续修正：按模型类型配置价格

模型价格统一入口按用途选择计价方式；已有模型参数自动读取，仅缺项补填。显式展示用途优先于执行类型，解决 ASR 仍按 Token 配置的问题。未修改模型路由、定价数据或历史账目，schema47 保持。见[验收收据](docs/maintenance/model-pricing-auto-20261113/README.md)。


## 2026-11-13 后续修正：完整用量、统一人民币与日期时刻

用量不再按币种排除历史记录，金额自动换算人民币；自定义起止日期与可选时刻取代逐小时选择器，渠道按实际账号分组，修复悬停遮盖。237 已部署，schema47 不变；50万条全历史性能门禁仍未达标。见[修正收据](docs/maintenance/usage-corrections-20261113/README.md)。


## 2026-11-13 指定生产补丁：用量看板与人民币计价

237已配套升级服务端／Web，schema45→47；增加区间汇总、模型调用分析、紧凑筛选与用户Key联动，价格按模型和渠道配置，新计价CNY、历史USD原值保留。ASR支持音频时长计价；其他数量单位尚未接入对应调用接口自动计量。保留现役路由／容量补丁与测试清理结果，未公开发版。见[部署收据](docs/maintenance/billing-deploy237-20261113/README.md)。


## 2026-11-12 专项补丁：旧会话与全局路由隔离（未公开发版）

- 已绑定原接入的原生续聊不再修改整个模型的活动接入、回切时间和切换计数；新会话继续按模型优化及正常故障切换规则选源。
- 流式/非流式与显式/匿名历史回归通过；build-test完整server/shared1460通过、15项既有忽略，部署流程4项通过。初次文件句柄上限导致的资源失败及重跑范围见维护记录。
- 仅部署服务端补丁，保留qiwolf.31的Web/CLI、现有Key、模型设置和旧会话；Cargo0.34.0/schema45不变。没有创建新公开版本或替换qiwolf.31官方资产。

见[维护记录](docs/maintenance/session-route-isolation-20261112/README.md)。


本文件记录本 fork 的变化。Cargo 版本仍沿用上游 **0.34.0**；fork 分发标签使用 `v0.34.0-qiwolf.N`，不改写上游版本含义。标签及可下载资产以 GitHub Releases 实际发布内容为准，源码发布与生产升级分别验收。服务端与 Web 资产须使用同一审阅提交构建。上游历史请参阅原项目发布记录。

## v0.34.0-qiwolf.31 — 本地重排优先与繁忙回退（2026-11-07，已正式发行）

- 修复跳过繁忙本地节点、实际尝试后备来源后，后备失败又回头排队等待本地的分支；云端优先且先失败、随后才遇繁忙本地时仍保留原有等待。
- 增加三个独立模型映射组成ordered共享目标链的回归：首选本地、次选本地、云端；分别覆盖渠道与凭据占用、恢复优先级、完整输入透传及无本地affinity。
- Cargo0.34.0/schema45保持；没有新增数据库迁移、权限、价格或结算规则。包升级不会自动修改用户路由、节点并发、GPU适配器批量或客户端超时。
- 配套补丁在build-test定向685项通过/4项忽略，Linux release构建通过；三项配置事务回归及生产六次完整300候选调用通过。配套程序与生产配置的验收不代替正式发行包验收；既有模型质量与能力证据保留原日期和版本。

精确源码`5f6d669f01ad23c76ebc053d3773fa014ac52247`的[main CI](https://github.com/qiwolf/tokengo/actions/runs/42386623068)与[发行流程](https://github.com/qiwolf/tokengo/actions/runs/42388000597)成功，9项公开资产及匿名GHCR/原生/容器独立验收通过（验收完成于北京时间2026-11-08）；正式包已完成生产切换和实际来源读回。见[qiwolf.31说明](docs/releases/v0.34.0-qiwolf.31.md)、[维护记录](docs/maintenance/rerank-priority-20261107/README.md)及[本版发行收据](docs/acceptance/2026-11-07-qiwolf31-release/README.md)。

## v0.34.0-qiwolf.30 — 查询性能与大请求维护（2026-11-07）

- schema45追加统计与账本覆盖索引、可重建的累计调用汇总和协议会话epoch；历史账目及模型归一、重试去重、金额和权限口径保留。
- 时间窗统计避免遍历终身调用历史；账本按覆盖索引筛ID并一次完成分页；供应商和账务目录复用单次请求快照。
- 普通路由策略按需要读取评分；协议过期清理分批执行，并在物理清理尚未完成时明确拒绝过期证明。
- 新增离线 `tokengo-server --migrate-only`，只迁移和预热统计，不启动监听、后台任务、业务恢复、日志或主密钥初始化。
- 新增百万宽历史、重度用户长窗口、配置目录、并发和扫描量回归门禁；生产与公开发行状态分别记录，不据合成测试宣称真实生产验收。
- 用量账本默认当前有效对象，仍可显式查询历史/全部对象；Chat、Responses、Messages请求体上限64MiB，保留超限拒绝与原生上游转发回归。

精确main CI、正式发行及9公开资产/匿名GHCR/原生容器独立验收通过，见[qiwolf.30收据](docs/acceptance/2026-11-07-qiwolf30-release/README.md)。无新原厂能力验收；长时间窗与配置容量边界保留。

## v0.34.0-qiwolf.29 — 2026-11-04（北京时间）

- 管理员recent/detail及attempt API统一供应商 · Key原备注，透传保留当前服务名；原channel_name/连接ID/物理名称与模型归因保持，缺名中性回退，同Key多连接不合并。
- 普通用户独立owner账号API/安全DTO提供本人最近/详情/分页及类型、模型、客户端统计，区分实际逻辑模型和入口，不返回上游配置/备注/路径/原始错误或其他用户信息。已记录Token与unknown/legacy分开，账号切换清缓存及页面取消保护迟到响应；统计说明桌面24px/窄屏16px对齐。
- schema44只新增owner历史索引，发行包保留43/44 SQL与SHA；旧MAX43测试期待维护为44并保留守恒断言，完整server lib564/0/2、routes28、owner API7、最新Web185/WASM通过，原生程序按非Web输入与字节同一复用。旧q28程序读写44另有合成库实测，未作生产回退演练。
- 隔离普通A/B/管理员真实Chrome九场景、最终5d布局单独渲染、生产合法管理员recent/detail、数据守恒、匿名401及本地BGE/CLIP 2+2探针通过后已正式发行。精确main CI Rust1603/0/9、Python13/WASM与9资产/GHCR/原生容器独立验收通过，重叠不累加；普通角色矩阵不冒充生产用户登录，公开WASM仅静态身份，无新原厂能力或历史成功率变更。见[说明](docs/releases/v0.34.0-qiwolf.29.md)与[安全收据](docs/acceptance/2026-11-04-qiwolf29-release/README.md)。

## v0.34.0-qiwolf.28 — 2026-11-04（北京时间）

- 透传请求详情显示当前服务名、记录时的客户端请求路径与实际转发上游路径；旧记录或缺名显示“未记录”，不展示内部透传标识，不从现配置推算历史。普通LLM实际模型、虚拟入口与接口合同保持。
- schema43只追加request_path/upstream_path两个nullable TEXT列，无默认/回填；只保存path，排除query。内部endpoint/model账务统计分类和转发语义保留。发行包附迁移SQL及SHA。
- 用户Key列表一次返回该用户各Key额度，移除N+1串行HTTP；保留零额度、无限额、停用/冻结、未配置及用户隔离合同，管理说明统一16px间距。
- build-test服务端与Web定向、三项旧行为红测、schema42→43迁移及旧q27程序在43读写隔离验证通过。配套构建、生产UI/6+6调用及两次独立UI见证通过后已正式发行；精确main CI Rust1591/0/9、Python13/WASM及9公开资产/GHCR/原生容器验收通过，见[本版收据](docs/acceptance/2026-11-04-qiwolf28-release/README.md)，重叠检查不累加，不冒称新原厂实测。

## v0.34.0-qiwolf.27 — 2026-11-03（北京时间）

- 总览按渠道新增独立display_label，普通LLM显示供应商 · Key备注，透传服务名保持。原channel_name、物理名称、备注、日志/模型、路由/auth和schema42不改。
- 仍按连接ID分组，不合并共享Key的多连接；卡片明确连接编号，与按模型统计区分。缺字段/错归属使用中性旧连接回退，未知历史ID不推断删除。
- build-test28路由/178 Web与本轮全新优化WASM通过；原生配套构建、生产部署/线上验收及其后推送正式发行已完成，见[版本说明](docs/releases/v0.34.0-qiwolf.27.md)和[收据](docs/acceptance/2026-11-03-qiwolf27-release/README.md)。本轮没有原厂模型或成功率计数变更。

- 配套生产升级、真实UI/6项后测完成后已推送正式发行；精确CI Rust1584/0/9/Python13/WASM及9公开资产/GHCR/原生容器独立验收通过。安全收据保留范围，不含真实Key备注或生产遥测。

## v0.34.0-qiwolf.26 — 2026-11-03（北京时间）

- 修复总览按渠道统计把现存HTTP透传服务误写成已删除：服务端以全部transport的ID/名称构建统计标签，面板优先采用统计中的名称并随刷新更新。
- 缺失名称返回null并显示“渠道 #编号（名称未记录）”；停用服务仍保留其真实名称，LLM管理名册、鉴权、路由、计费及数据库schema42不变。
- 代码`4292682`在build-test通过26项路由集成、177项Web单元及优化WASM构建；沿用逐文件输入哈希一致的既有检查，不与q25结果累加，不冒称完整workspace或新原厂实测。配套程序/面板发行和237部署收据见[版本说明](docs/releases/v0.34.0-qiwolf.26.md)及[本轮收据](docs/acceptance/2026-11-03-qiwolf26-release/README.md)。

- 精确c939的GitHub完整Rust1581/0/9、Python13与WASM通过；正式发行公开9资产/GHCR/原生/容器独立验收通过，237程序/面板已配套升级，真实Chrome名称和6项现有调用通过。透传成功率口径不变，完整边界见本轮收据。

## v0.34.0-qiwolf.25 — 2026-11-03（北京时间）

- 新建接入增加 OpenCode Go/按量、CommandGo 和 OpenDesign 服务商预设；OpenCode 官方协议入口读取对应共享目录，新建 Go API 凭据初始化独立客户端标识及稳定会话模板头，保留已有配置。
- 最近调用和请求详情展示实际渠道名称/ID与选中模型，保留虚拟入口；运行日志补齐请求、渠道、逻辑模型和真实上游模型的关联，覆盖 JSON/SSE、失败与取消。
- 纳入 `1491d08` OpenCode Go 端点/session-header 运维记录、`862ceb7` 服务商预设及 `d631011` 请求渠道可见性。Cargo0.34.0/schema42不变，无新原厂模型验收。
- build-test服务端定向751通过/2项原有忽略、Web176通过、release WASM构建及1440/390合成API浏览器验收通过；此前实测按原版本引用，不相加或冒充新测。精确源码`3368cd6a29d8`的build-test完整Rust1579/0/9与Python13/6/3通过，[main CI](https://github.com/qiwolf/tokengo/actions/runs/41574671111)和[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41574711093)成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.25)已公开9资产；与此前定向数量不累加。公开9资产/GHCR/原生/容器独立验收通过；公开WASM静态身份已核对，浏览器行为沿用源码一致的先前证据。本地原生/WASM发布构建、打包及校验均通过，全部日志和产物已取回Mac，生产未升级，见[版本说明](docs/releases/v0.34.0-qiwolf.25.md)与[本轮收据](docs/acceptance/2026-11-03-qiwolf25-release/README.md)。

## v0.34.0-qiwolf.24 — 2026-11-02（北京时间）

- 补齐多层反代来源 IP 运维指南及可信代理配置，归档 237 已上线的 Nginx 修复；公网请求来源链路及伪造头覆盖检查通过，模型推理与新增公网请求数据库记录未在此次配置验收中复测。
- 纳入此前 main 的错误响应测试时序维护 `0e393f8`，分离行为截止与外层 watchdog，不改变生产超时、回退或终止逻辑。
- Cargo0.34.0/schema42不变；应用业务逻辑、依赖和模型能力没有新增。更新二进制或镜像不会自动修改现有 Nginx，须按[来源 IP 指南](docs/reverse-proxy-client-ip.md)单独核对配置。
- 本次已正式发行，精确提交与新资产验收见[版本说明](docs/releases/v0.34.0-qiwolf.24.md)和[发行收据](docs/acceptance/2026-11-02-qiwolf24-release/README.md)；此前版本的 CI、真实模型和生产证据不冒称本版新测。

## v0.34.0-qiwolf.23 — 2026-10-29（北京时间）

- 修复已验证OpenAI OAuth连接与精确Terra模型的`none`误拦；最新目录与实际接口能力不一致时，以来源身份限定的实测补充保留有效请求，不全局放开、不改写客户端语义。
- 推理设置区分上游声明、实测补充、内置兼容及人工设置，支持跟随来源、追加、覆盖；列表与默认值一次事务保存，保留旧配置语义及来源变化失效保护。
- 修复追加模式误收窄DeepSeek原生别名及编辑档位后默认选项显示/提交不一致的风险。
- Cargo0.34.0/schema42不变；源码5c6efa71da32的build-test完整Rust1570/0/9、Python13/6/3、native release及WASM check通过。生产整包冷备升级、DSH Terra Default及线上追加/覆盖/默认一次保存、无效默认保护与清理通过。Web沿用经源码一致性核对的既有WASM release产物。[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40884046534)与[发行流程](https://github.com/qiwolf/tokengo/actions/runs/40884478643)均成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.23)于2026-10-29T13:53:57Z公开9个资产；公开9资产下载、匿名GHCR及原生/容器独立验收通过，见[版本说明](docs/releases/v0.34.0-qiwolf.23.md)及[收据](docs/acceptance/2026-10-29-qiwolf23-release/README.md)。

## v0.34.0-qiwolf.22 — 2026-10-28（北京时间）

- 修复DeepSeek前导developer角色、Responses工具索引转换，恢复Terra及其他模型用途维护；只改TokenGo，不要求DSH、AG/HS或其他客户端修改。
- 补齐W01–W11核心兼容：精确来源/型号/协议参数合同、strict三态、原生签名密文归属、Kimi summary历史、MiniMax split思考与工具、百炼workspace及运行时身份隔离。
- 未充分验收显示范围，不关闭合法原生调用或可表达转换；未知原生输出上界使用明确标注的本地预算估算，保留权限、归属、真实额度及不能表达的具体请求校验。
- 保留cache/reasoning用量子集、raw usage与中性request_id；Messages JSON/SSE用有界tokengo_metadata携带trace，不将未知语义字段静默丢弃。
- 新增静态兼容诊断、15秒可取消独立验证和运行时标准API采集；保存不联网，OAuth/向量/重排进入现有真实探针。修复弹窗卸载后的异步访问和键盘焦点。
- 受影响服务端699项及Web171项通过；SDK对照24+3项、硅基流动4个精确托管型号14次实际调用通过。厂商官方账号、其他型号及可选新执行器未实测，不外推支持保证。
- 已正式发行，精确main CI Rust1560/0/9、Python13及WASM通过；9资产/GHCR/原生/容器/Key生命周期独立验收通过，237已整包升级且公网普通问答与账务通过。[最终收据](docs/acceptance/2026-10-28-qiwolf22-release/README.md)保留字面标识复述未充分验收及原失败，不停用相关功能。
- Cargo0.34.0/schema42不变。分批证据及限制见[第四批验收](docs/acceptance/2026-10-28-provider-p1-batch4.md)、[核心审计](docs/acceptance/2026-10-27-provider-core-audit.md)和[版本说明](docs/releases/v0.34.0-qiwolf.22.md)；公开发行与237升级分别附最终收据。

## v0.34.0-qiwolf.21 — 2026-10-27（北京时间）

- 修复新增同名别名被历史路由白名单排除后，在默认模型页无法发现的问题；增加无可用连接查看入口，区分全局停用与没有可用连接。
- 路由编辑器列出失效旧目标并允许逐项从草稿移除；取消还原，空范围或残留失效目标仍拒绝保存，保留其他策略字段及显式来源约束。
- 不改客户端断开/取消行为，不修改AG/HS；Cargo0.34.0/schema42不变。升级不自动替换私有路由，需要管理员明确选择来源。
- 已有Web153项及真实页面14项验证，正式发布结果见[版本说明](docs/releases/v0.34.0-qiwolf.21.md)和[发行收据](docs/acceptance/2026-10-27-qiwolf21-release/README.md)。

本版已正式发行，精确源码`153c9db127c3`的完整CI1398/0/5及发行流程成功；9个公开资产、GHCR匿名拉取和原生/容器独立运行及Key生命周期验收通过。见[最终收据](docs/acceptance/2026-10-27-qiwolf21-release/README.md)。

## v0.34.0-qiwolf.20 — 2026-10-26（北京时间）

- 修复原生历史单owner4096条满额导致上游200被改为网关503；以最近500条软窗口、24小时冷却及有界回收取代原硬上限，保留30天硬TTL、全局保护及来源隔离。
- 普通请求直接适用，不要求客户端修改；撤销专用stateless header方案，AG/HS恢复原件。
- 管理员列表与最近调用新增Key归属组合显示，保留原名称、权限和账务。
- Cargo0.34.0不变；schema42仅新增覆盖索引。验证、升级与回滚边界见[版本说明](docs/releases/v0.34.0-qiwolf.20.md)和[发行收据](docs/acceptance/2026-10-26-qiwolf20-release/README.md)。

本版已正式发行，精确源码`8ea6c37b3a62`的完整CI1393/0/5及发行流程成功；9个公开资产、GHCR匿名拉取和原生/容器独立运行与Key生命周期验收通过。见[最终收据](docs/acceptance/2026-10-26-qiwolf20-release/README.md)。

## v0.34.0-qiwolf.19 — 2026-10-26（北京时间）

- 优化管理目录的重复路由/评分读取、总览多次统计扫描，以及页面串行加载；统计保留重试、归一与未知用量口径，执行授权仍实时复核。
- 兼容诊断完全独立于保存、正常调用与配置回退；取消自动续验及样本容量门槛。
- 匿名 Responses opaque 续接无需额外会话头，保留唯一来源和身份隔离。
- 补齐 Key 池、本地节点轮询及共享/私有虚拟路由的配置说明。Cargo0.34.0/schema41不变，见[版本说明](docs/releases/v0.34.0-qiwolf.19.md)。

本版已公开发行，精确源码`9a2276d96f6a`的完整CI1377/0/5及发行流程通过；9资产、原生/容器与Key生命周期已独立验收。现有实例三轮暖页面加载均低于1秒；超时配置入口勘误及证据见[发行收据](docs/acceptance/2026-10-26-qiwolf19-release/README.md)。

## v0.34.0-qiwolf.18 — 2026-10-25（北京时间）

- “新建渠道”直接进入已审核的两行家族Logo、更多、API/OAuth、模型和参数流程；取消未保存草稿不建空渠道，提交不确定时防重复，不级联删除可能已保存的凭据。
- Kimi、MiniMax中国/Global、Copilot默认公开client ID可发起device授权；Copilot仅接账号目录明确支持Chat的模型，MiniMax公共目录不冒充账号权益。令牌、取消、轮询和刷新保护保留。
- 按供应方/认证/协议/模型匹配参数与`none`，保留显式字段、上界、预算和无损转换约束；新增家族/渠道/来源HTTP(S)代理与明确直连。
- 修复已知输出上限在省略默认值生成前未生效的问题；默认值收窄后重算账务预留边界，客户端显式上限仍保留或拒绝，不自动缩小。
- Cargo0.34.0不变；schema40→41新增加密设备授权表及索引，新装和升级均由源码迁移。不会分发生产账号、密钥或私有数据库配置。
- 本版已公开发行，精确源码`1b672c8d34ca`的[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40181428585)和[发布流程](https://github.com/qiwolf/tokengo/actions/runs/40182556647)成功；完整工作区Rust1345通过/0失败/3忽略，Python各组分别记录，9个公开资产和GHCR及原生/容器验收通过。真实用户OAuth与模型验收边界保留，见[版本说明](docs/releases/v0.34.0-qiwolf.18.md)和[发行收据](docs/acceptance/2026-10-25-qiwolf18-release/README.md)。

## v0.34.0-qiwolf.17 — 2026-10-25（北京时间）

- 官方OpenAI Luna与DeepSeek的推理关闭兼容随产品分发，新安装和旧缓存升级无需手工SQL；保留手工列表及默认设置。
- DeepSeek目录effort字段解析、协议原生关闭开关和跨协议关闭意图保留，冲突显式拒绝。
- 包含此前移动端模型分类与筛选紧凑布局。Cargo0.34.0/schema40不变。
- Cargo0.34.0/schema40不变。本版已公开发行，精确提交`0aced3ddbdcc`的main CI和发布流程成功；9个公开资产与GHCR镜像已独立验收。见[版本说明](https://github.com/qiwolf/tokengo/blob/main/docs/releases/v0.34.0-qiwolf.17.md)与[发行收据](https://github.com/qiwolf/tokengo/blob/main/docs/acceptance/2026-10-25-qiwolf17-release/README.md)。

## v0.34.0-qiwolf.16 — 2026-10-25（北京时间）

- 本地向量/重排按请求轮询及入口隔离游标，保留已有权限、Key粘性与故障切换边界。
- OAuth结构化输出、输出上限与Responses别名，截断/密文终态保真和准确用量预占结算。
- 运行日志字节边界、代次计时器与机器权限/审计修复；接口限定的rerank用量识别。
- Cargo0.34.0/schema40不变。本版已公开发行，精确提交`2702757fe472`的main CI和发布流程成功；9个公开资产与GHCR镜像已独立验收。见[版本说明](https://github.com/qiwolf/tokengo/blob/main/docs/releases/v0.34.0-qiwolf.16.md)与[发行收据](https://github.com/qiwolf/tokengo/blob/main/docs/acceptance/2026-10-25-qiwolf16-release/README.md)。

## v0.34.0-qiwolf.15 — 2026-10-25（北京时间）

- 统一控制台字号、按钮、表单、表格与信息密度；页面主次层级和明暗主题保持一致，窄屏布局按可用空间调整。
- 系统设置按接入与密钥、请求参数、运维凭据、账号安全、维护与日志分组；切换保留未提交的输入。
- 整理用户编辑、Key 管理、模型映射等关键弹窗；用量改为紧凑标签，长名称自适应，固定操作区保持可见。复制加载、成功与失败反馈使用预留区域，避免改变弹窗尺寸。
- 统一包括无显式 type 文本框在内的输入边框、圆角、字体与宽度；修正文本域聚焦、错误状态红边和简单弹窗字段间距。
- 价格入口明确为配置、调整或沿用历史版本，继续创建新版本，保留历史价格与账目；业务接口、权限、保存与删除逻辑保持不变。Cargo0.34.0/schema40不变，无数据库迁移。

本版已公开发行：精确提交`c3ecd31250f0`的main CI和发布流程成功；本地合并构建及原生/容器测试通过，9个附件和镜像已发布。见[本版说明](docs/releases/v0.34.0-qiwolf.15.md)和[发行收据](docs/acceptance/2026-10-25-qiwolf15-release/README.md)。

## v0.34.0-qiwolf.14 — 2026-10-24（北京时间）

- 账务按额度、价格和用量账本组织，显示主体名称并区分有效配置与历史；补齐管理操作，拆分查询、重置、返回最新页与分页，保留历史账目。
- 上游模型映射支持确认移除、保存生效、取消编辑及重新添加；重选停用模型有恢复反馈，同一上游可配置不同本地别名，依赖冲突整次回滚。
- 修复共享模型候选与执行来源不一致；管理员显式共享目标使用供应方有效来源，普通/私有白名单和实时授权边界保留；刷新候选不丢编辑草稿。
- 237 共享入口真实调用 DeepSeek 返回 200，23+8=31 Tokens，单请求/尝试/账本一致并完成结算；按用户确认保持未定价，金额字段为 null，不表述为 0 元或金额扣费已验。临时配置已归档撤销，历史逐行守恒。Cargo0.34.0/schema40不变，发行状态及验证边界见[本版说明](docs/releases/v0.34.0-qiwolf.14.md)。

发行源码 `1386fa2d410ece30e1a24009e21fa9a1979cdd01`，[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40090424619)及[发布流程](https://github.com/qiwolf/tokengo/actions/runs/40091159611)成功，9资产已发布。build-test完整1182/0/3、Python22及最终SHA native/WASM和原生/容器运行通过；公开9资产匿名校验、实际GHCR拉取及原生/容器独立验收通过，见[发行收据](docs/acceptance/2026-10-24-qiwolf14-release/README.md)。本次公开发行未再次升级237。

## v0.34.0-qiwolf.13 — 2026-10-24（北京时间）

- Chat→Responses 转换兼容仅含 effort 的 reasoning 对象，保留标准 reasoning_effort 和客户端显式优先级；冲突或无法无损转换的属性明确拒绝。
- 原生协议、来源能力校验、实时授权与400回退开关保持既有合同。Cargo0.34.0/schema40不变；发布和237升级证据见[本版说明](docs/releases/v0.34.0-qiwolf.13.md)。

发行源码`825285e12997ae1e07e1e4e4dce6a45b8b3c6793`；main/发布CI成功。本轮build-test完整1166/0/3、Python22及native/WASM构建通过；公开9资产与原生/容器运行验收通过。237已冷备升级，既有Key推理、授权、Key生命周期和300×4096向量/重排真实回退通过。见[发行收据](docs/acceptance/2026-10-24-qiwolf13-release/README.md)及[升级收据](docs/acceptance/2026-10-24-qiwolf13-upgrade237/README.md)。

## v0.34.0-qiwolf.12 — 2026-10-24（北京时间）

- 按名/ID加载命中路由与private/shared策略，兼容续验不再重复展开无关完整目录；保留七类元数据语义、旧名称优先级及实时授权，仍有少量metadata扫描，不宣称O(1)。
- 精确适配SiliconFlow BGE-M3原生1024维的冗余dimensions参数；其他来源/模型/维数不变。
- 收录Key操作、服务商模型/映射、推理设置、虚拟策略和透传表单的已有布局整理。
- 发行源码`6bf36fa917cd87209286c88a805ddc2cb6e52669`；main CI完整Rust1160通过、0失败、3忽略。本轮build-test Web125/Python22及native/WASM、公开9资产和原生/容器独立验收通过；后端172文件与此前证据相同，本轮未重跑build-test完整workspace。本轮未升级生产237，仍为private0d0补丁。见[版本说明](docs/releases/v0.34.0-qiwolf.12.md)与[最终收据](docs/acceptance/2026-10-24-qiwolf12-release/README.md)。

## v0.34.0-qiwolf.11 — 2026-10-24（北京时间）

- 保留 Chatbox 订阅路径的 system 指令，兼容已观测的非流式订阅响应元数据。
- Responses 支持显式客户端会话，缓存标识不用于会话绑定；不透明历史缺失绑定时返回明确错误，保留跨来源和凭据归属保护。
- 向量/重排虚拟入口使用真实后端能力，不以 300×4096 验收样本限制请求；保留全文与候选，支持 token/base64，精确处理真实容量拒绝后的获准来源回退。
- 完整凭证 v4 使用固定双次采样和有界来源重复噪声校准；逐来源续验、旧证据连续性及短文本严格检查保留。补充长负载、真实超时/503 回退及冻结中文召回复核。
- GPU 官方分词器和 8192 窗口为现场独立配置，不随网关包自动应用。既有热修复与本次公开发行分别验收；本次未升级生产。见[版本说明](docs/releases/v0.34.0-qiwolf.11.md)。

发行源码`551f1c1487a1f262725d916cfc3dbfcda874fbe8`，[精确提交CI](https://github.com/qiwolf/tokengo/actions/runs/39982597664)及[发布流程](https://github.com/qiwolf/tokengo/actions/runs/39984393819)成功。build-test完整Rust工作区1144通过、0失败、3忽略，另22项Python通过；native/WASM构建、9个资产匿名校验和正式原生/容器独立验收通过。见[最终收据](docs/acceptance/2026-10-24-qiwolf11-release/README.md)。阶段性检查与重复运行不相加。

## v0.34.0-qiwolf.10 — 2026-10-23

- 修复管理员停用用户Key后双方都无法删除：停用、暂停或撤销均可删除，启用中的Key仍受保护。
- 删除原子永久撤销并保留父链、账务与审计，管理员停用不能由本人重新启用；见[版本说明](docs/releases/v0.34.0-qiwolf.10.md)。

- 发行提交`b619c57fb9beddf30936ab71789ea969255d1f32`，build-test完整工作区1108通过、0失败、3忽略，另22项Python通过；历史阶段和CI重复覆盖不相加。精确提交CI、9个公开资产及原生/容器验收（含旧管理列表/删除通道）通过；237冷备升级及真实调用/授权/Key验收通过，见[完整收据](docs/acceptance/2026-10-23-disabled-key-upgrade/README.md)。

## v0.34.0-qiwolf.9 — 2026-10-23

- Key 创建成功后直接显示完整值并提供自动复制与重试；已撤销 Key 可从日常列表删除，保留父链、用量、账务和审计。
- 用户新 Key 使用服务器主密钥加密留存，列表可再次显示、复制；旧版本仅存摘要的 Key 明确提示无法恢复。按本人/管理员权限读取，响应禁缓存，审计不保存明文，已删除 Key 不可读取。
- 修复管理员嵌套弹窗中复制提示成功但未写入系统剪贴板的问题；相关功能已在237验收，详见[再次显示记录](docs/acceptance/2026-10-23-key-reveal/README.md)。

本轮范围为`0ecd357`、`9d21454`、`8cc0c34`，最终发行提交`8598fc070ca4a91e700d5748947d0343766ad06b`。发行源码 `8598fc070ca4a91e700d5748947d0343766ad06b`；[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39898866368)与[打包发布](https://github.com/qiwolf/tokengo/actions/runs/39898890902)均通过。9个公开资产匿名下载校验、GHCR匿名按摘要拉取、原生与容器Key运行检查及无.env固定SHA Compose启动/重启/同卷重建通过。最终发行源码在build-test完整工作区测试为 **1103通过、0失败、3忽略**，另 **22项Python通过**；精确提交GitHub CI独立成功，不把CI、214项历史定向检查或补丁重复运行相加为唯一测试总数。原生包SHA256 `8ef62e86b8f845add9d1404432980afb8776b7071ada89f39a740c11b26cea3a`；镜像 `ghcr.io/qiwolf/tokengo@sha256:a25ef92a226b8921e3339d744e718572f10fd7bf7e7b4258e1e8c77d7aa5250a`。见[本版收据](docs/releases/v0.34.0-qiwolf.9.md)。历史Hermes Key无密文不能恢复，既有Key不自动替换。现场部署与公开产物分别验收，未因本轮公开验收升级237二进制。

## v0.34.0-qiwolf.8 — 2026-10-23

- 向量与重排支持经过真实来源兼容检查的多目标链，验证维度、数值或排序一致性及输出结构，证据绑定来源与配置；连接、超时、5xx和无效输出可安全回退，400/429遵守显式开关。
- 兼容证据提前自动续验、逐来源隔离与恢复。云端续验失败不阻断身份未变且核实健康的 GPU；全局证据损坏或全部来源不可用时明确拒绝，首次/手动保存仍完整校验，不放宽输入域和会话/流式保护。
- schema40增加管理员共享虚拟模型；用户只授权共享入口、底层设为仅内部调用时，不能直接调用或借私有策略绕过。共享与私有入口支持回收站删除/恢复，恢复后保持停用，保留历史与审计。
- 透传服务独立列出并支持新增、管理、删除；用户与 Key 增加 `allowed_services` 范围，父级限制取交集，兼容既有逐 Key 授权；普通用户仅见获准目录，排队后复核实时权限。
- 密码显示开关使用眼睛图标并固定背景；新建用户自动生成密码，保存成功后复制账号、显示名和密码，失败可提示并重试，普通 HTTP 的系统剪贴板回退有专项验证。
- 正式目录按供应商与用途展示，展示名称/用途独立于 API 调用名及实际路由类型；音频、工具可明确分类。整理保持来源/供应商身份、授权、价格、凭据、配置指纹和调用顺序。
- build-test首轮服务器/Web共1054通过、3忽略，追加目录用途检查149通过（含重复覆盖，不能相加为唯一测试总数）；现场实例已完成有限真实向量/重排调用、内部模型403和配置守恒验收。发行源码 `ca008c7acfcc53d49c5c59670dd123fc28c37a5b`；[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39835960738)与[打包发布](https://github.com/qiwolf/tokengo/actions/runs/39837203892)通过。Linux x86_64 原生包与 linux/amd64 容器已公开，9个资产匿名下载校验、GHCR按摘要匿名拉取、无.env的Compose启动以及原生/容器实际运行和重启/同卷重建通过。最终完整workspace与GitHub CI各1095通过/3忽略，另22项Python通过，历史阶段数量不叠加；详见[版本说明](docs/releases/v0.34.0-qiwolf.8.md)与[验收状态](docs/acceptance-status.md)。Cargo仍为0.34.0。

## v0.34.0-qiwolf.7 — 2026-10-22

- 修复发布 Compose 默认引用不存在的 `tokengo:local`：生成明确的 GHCR SHA `image:` 行，移除发布配置中的源码 `build`。
- 离线镜像保留与 Compose 一致的 GHCR SHA 别名及原本地 SHA 标签；导入后无需额外改标签。源码构建模板保持原行为。
- `build-test` 已通过发布配置回归、真实产品双标签 save/load，以及 qiwolf.7 公开新产物匿名获取、Compose 启动、Linux 原生运行和容器生命周期验收；精确提交与验证范围见[版本说明](docs/releases/v0.34.0-qiwolf.7.md)和实际 Release。本次无 Rust 业务或数据库 schema 改动。

## v0.34.0-qiwolf.6 — 2026-10-21

已[公开发布](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.6)，源码 `d5660992a6a1ef0b320ff143a19404ac3abad23e`。精确提交的[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39557401353)为998通过、0失败、2忽略，另有13项Python测试及WASM检查通过；[Linux AMD64 打包与发布](https://github.com/qiwolf/tokengo/actions/runs/39557540103)、9个公开资产校验、匿名原生包下载/GHCR拉取和原生包/容器隔离运行均通过。隔离运行使用Linux AMD64仿真，不代表ARM64发行或性能验收。完整部署与账务边界见[验收状态](docs/acceptance-status.md)。

- Rust 原生 HTTP 路径前缀透传，最长匹配、可选前缀剥离、业务路径白名单、独立 VKey 授权；支持原始二进制、multipart 与流式响应。
- 上游静态 Header 加密保存、配置不回显；本地 api-key VKey 兼容、凭据冲突拒绝、禁止自动跳转/解压/重试，过滤 hop-by-hop 头。
- 复用 RPM、并发、预算、不可变按次价格及持久账本；未知结果保守扣预留金额，token 保持未知。手动 HTTP 诊断走系统账本，不扣用户额度。
- 渠道页新增透传管理与手动检查，迁移 schema39；内部渠道不进入 LLM 模型目录与普通渠道管理。透传管理仅 root，未加入站点运维令牌的动作清单。
- 新增可选MinerU标准库客户端与安全合同测试，健康/上传均支持私有文件或环境凭据；原生包携带完整开发/用户文档与工具。已完成部署实例schema39迁移与Face/CLIP合成业务逐字节对比、MinerU合成PDF同步解析验收；临时测试配置已清理，既有调用方未切流。MinerU原生异步接口未支持，不自动停用其他网关。详见[开发合同](docs/passthrough-development.md)、[使用与边界](docs/passthrough.md)、[参考实现](docs/references/litellm-passthrough.md)。

## v0.34.0-qiwolf.5 — 2026-10-21

新增部署者智能体的独立运维令牌。Cargo 仍为上游 0.34.0；本版构建、CI、附件和镜像摘要以 Release 实际记录为准。

- root 在“设置 → 运维令牌”以当前密码签发具名令牌，完整明文仅展示一次，数据库仅保存摘要。固定一档 `site_operations` 权限；默认90天，可选1–365天，最多20把未到期且未撤销令牌。
- 机器通过独立身份、能力清单和审计接口接入；90项明确登记的业务动作涵盖渠道、模型、路由、探针、普通用户、业务 Key、价格、预算与脱敏诊断。新增接口默认拒绝；不提供宿主 shell 或部署控制。
- 支持单把/全部撤销和 root 安全重置；普通改名或改密保留独立运维令牌，安全重置撤销 root 会话及运维令牌。令牌不能管理 root 安全、再签发运维令牌、读取历史密钥明文或直接作为推理凭据。
- 机器写入使用独立审计身份；撤销后的异步写入被阻止，审计失败回滚业务写入。诊断过滤原始内容、错误体和凭据，拒绝保存或返回包含认证回显的模型目录。
- 增加文档和 Python 标准库只读接入示例，修复撤销后列表状态刷新与控制台页头垂直对齐。
- schema38 新增运维令牌与实例身份存储。独立部署已验证37→38迁移，原有表及SQL对象保全；回滚必须恢复与旧程序配套的升级前数据库，不能只回退程序。

本地工作区969项通过、0失败、2忽略；最终运维专项17项通过，并完成 WASM 构建、隔离浏览器与独立部署的身份、90项能力、禁止动作、审计及撤销验证。没有为本功能进行全供应商或全部客户端验收。详见[本版说明](docs/releases/v0.34.0-qiwolf.5.md)与[运维令牌](docs/operations-tokens.md)。

## v0.34.0-qiwolf.4 — 2026-10-21

汇总 qiwolf.3 后的渠道、用户、路由、账务和探针改造。发布源码 `15c11c00fa31d3a498a5f86e16d23e20f2bb6503` 的 Rust/WASM CI 已通过（944通过、0失败、2忽略）；同提交 Linux AMD64 原生包、离线镜像与 GHCR 版本镜像已发布，下载校验、匿名拉取和隔离持久化生命周期验收通过。业务验收基线为 `febb2c91ff51516716a4a40c502d7b41316796f9`，发布封装不扩大其真实供应商验收范围。

- 控制台改为按任务打开弹窗，用户设置分区，统一按钮轮廓、输入尺寸、操作列及紧凑模型卡片；“诊断与分组”不再使用旧配置名称和内部编号作为主要信息。
- 上游 Key 列表与编辑、选择模型分开；管理员可显式查看/复制原 API Key，空值保存继续使用原密钥。模型输入框自动读取该 Key 目录，支持搜索、多选及手工输入，每项对应上游模型名与可选本地映射名。
- 统一用户新增、编辑、启停与删除归档。删除撤销其 Key 和登录、清理可变引用，保留稳定用户与财务历史身份；普通用户仅能恢复自己暂停的 Key，不能绕过管理员停用或撤销。
- 渠道删除在事务中清理所属 Key、模型映射、授权与路由引用；保留历史请求、账本与价格证据。最后一项显式授权移除后保持空集合拒绝全部；受影响的空虚拟链/时段停用，避免隐式扩大调用范围。存在运行请求或未结算项时拒绝删除。
- 用户与 Key 新授权候选仅列可见模型。原兼容隐藏/目录外授权在折叠区保留，只能撤销；取消不提交，修改其他字段不丢弃旧授权。目录读取失败不扩大候选范围。
- 模型路由、回退与协议参数改为页面控件，价格按供应方、Key 与接入地址选择；修复非认证请求头同步及错误模型映射诊断。原生推理档位继续使用模型元数据与请求参数，不新增后缀模型。
- 新增管理员自定义探针管理：新增、编辑、保存/取消、启停、删除及手动/定时执行；支持状态、延迟、内容或向量维度断言，带版本冲突保护、超时、响应上限和运行租约。
- 探针覆盖普通 API、已绑定 OpenAI OAuth Responses、独立搜索与网页提取。OAuth 走实际刷新链和有界 SSE 收集，不依赖上游 MIME 标签；工具走各自请求结构与请求单位，页面仅提供真实可用类型。
- 所有自定义探针进入系统诊断账本，不借用用户或 VKey、不扣用户额度。记录实际 Token/请求次数及价格快照，缺价和订阅成本保持未知，取消/重启沿用持久结算恢复；来源/Key 并发门及工具 QPS 与业务请求共享。
- 补充隐藏授权、来源迁移、OAuth MIME/gzip/流、工具标准化、取消/限流、计费幂等与用户预算隔离回归。已完成有限真实 OAuth、Search、Fetch 调用及桌面/手机表单检查；本轮未重新执行 960 次真实压力测试，不代表全部供应方或订阅能力验收。

详见 [自定义探针](docs/custom-probes.md)、[渠道与 Key 池](docs/provider-key-pools.md)及[验收状态](docs/acceptance-status.md)。源码归并、正式分发与目标升级分别核验，Cargo 仍为 0.34.0。

## v0.34.0-qiwolf.3 — 2026-10-20

现有本地配置归并与按 Key 模型目录；运行提交 `f2943d9707e16b231af7e291d4688f3e307ccc4f`。GitHub Rust/WASM CI通过（869通过、0失败、2忽略）；同提交原生包与离线容器已校验发布，目标原生升级、线上界面和自有Chat/Embeddings/Rerank有限调用验收通过。

- 上游 Key 管理先显示已有凭据及配置状态；新增/编辑按动作打开，空密钥保留已配置值；刷新后保留展开状态，失败可见并支持重试。
- 支持以已保存或未保存 API Key、本地指定地址、已绑定 GPT OAuth 账号探测模型目录，目录可搜索多选，输入框也可下拉选择或手工填写。探测不发送推理请求，不保存草稿、不改模型映射和权限；账号目录可更新元数据缓存。
- 上游模型名在前、本地映射名在后，新映射留空沿用上游名；已有映射名保持以保留授权与历史。
- 修复目录读取期间凭据变化的旧结果应用、跨地址重定向认证泄露、空列表/错误无反馈；默认收起已停用渠道，入口可恢复显示。
- 现网既有“自有 GPU”五渠道已明确归并为一个本地供应方，保留五个来源和凭据原ID、URL、模型、Key密文及执行限制，粘性精确转移。该项为备份后独立配置迁移，不通过启动时按IP自动推断，不随分发包擅自修改其他部署。

## v0.34.0-qiwolf.2 — 2026-10-20

控制台交互与本地多地址；运行提交`3d5c448c408664a14ac0c4400c3dd70f63f2694b`。Rust/WASM CI通过，859项通过、0失败、2忽略；同提交原生包及离线容器已验收、发布，目标已升级。

- 用户列表、新建、账号与授权、API Key 分开显示；修复“新建用户”缺乏反馈。已开通账号显示真实登录名，历史未开通用户显示明确提示与开通入口。
- 统一控制台按钮、文本框、选择框和复选框点击尺寸；推理档位选择限制宽度。
- 模型启停状态与操作分开；Key 可直接启用或停用。模型详情使用 Key 备注与 API 地址，内部编号和数据库标签不再铺在主界面。
- 简化推理说明，识别依据放高级详情；读取失败或未完成时禁止保存，避免清空原配置。
- schema 37 新增显式本地多地址渠道；同 IP 不同端口的模型、密钥和轮换保持独立，重启不拆散分组。普通在线渠道继续使用统一地址。

## v0.34.0-qiwolf.1 — 2026-10-20

本 fork 首次双版本分发：Linux AMD64 原生包与离线容器镜像，同一精确提交构建。完整历史功能及验证边界汇总如下。

### 渠道 Key 池与用户私有路由

- 渠道绑定唯一API URL，渠道内多上游Key、多模型；可编辑URL、策略及429/400开关，凭据支持备注、顺序、并发限制、轮换和停用保留。
- 同用户跨VKey保持上游Key粘性；并发模式分散不同用户。CAS保护并发错误切换，逐次复查排队期间身份；原生会话pin更强，流提交后不重放。
- 普通用户可用私有虚拟模型名点选1～16个真实目标，设置顺序、429/400以及每周时段/时区/默认链；版本冲突409，不扩大实际目标权限。向量多目标仍拒绝。
- 新OAuth首Key明确Responses及输入/输出边界；搜索/提取Key显式声明能力、账户限流组及QPS，不复制其他账户范围、认证头或价格。
- schema35/36保留原source/Key/ACL/费用/会话身份，旧来源按唯一URL与适配语义整理。已对真实冷备副本核验所有受保护旧表及schema、二次迁移幂等；已按运行代码ad4aea1完成目标schema34→36迁移保护核验，旧数据保全。
- 修复用户及Key管理已有额度回填的USD单位；用户列表支持搜索，默认收起已停用历史用户。

### 统一用户第一阶段

- 用一个“用户”入口原子创建普通用户、登录凭证、授权及可选金额上限；历史用户在原详情补开登录，不更换既有用户/Key/账本身份。根管理员保持独立安全身份。
- 普通用户使用 Cookie+CSRF 自助创建、收紧、停用、撤销自己的 Key，明文仅创建时显示一次；固定32把活动 Key，不能提升父用户/父链权限或费用上限，不能复活已撤销 Key。
- 用户和 Key 共用点选策略控件，区分继承与空白名单，保留旧隐藏值，拒绝含未知字段的有损保存。旧 users/accounts API 保留兼容，主界面不再显示手动关联。
- 本阶段不新增 schema，不实现用户到期、自助开关、月套餐或原始 Token 权益；已有整数 microUSD 金额上限继续沿用。首阶段4896092已单独完成CI及部署；新池集成后全仓852通过/0失败/2忽略、Web62项通过，隔离浏览器和新池960次自有模型记账闭环通过，同一运行提交ad4aea1的GitHub Rust/WASM与双分发CI、目标原生部署现已通过；Policy版本冲突409仍未实现。

### 容器封装与分发

- 新增固定 Rust/Trunk 工具链的源码多阶段 Dockerfile，以及复用已验证同提交 Linux 包的镜像构建路径。镜像包含服务端、CLI 和 WASM 控制台，运行用户为 UID/GID 10001。
- 增加回环端口、只读根文件系统、持久数据卷、JSON 就绪检查与日志限额的 Compose 示例；CI 隔离验证首次设置、鉴权、WASM、主密钥权限、重启持久化及正常停止后归档离线 AMD64 镜像与校验和，不自动发布公共仓库或迁移现有生产部署。
- 增加首次安装、卷/主密钥备份、离线分发、升级及配套数据库回滚说明。
- 服务端响应 SIGTERM/SIGINT，默认最多120秒等待 HTTP 请求排空（可配置），再最多10秒补写账务；超时或补写失败非零退出，保留未决用量与持久 outbox 的恢复边界。systemd 与 Compose 停止窗口均调整为150秒，不声称后台探针全面静默。

### 并发记账与协议合同复核

- 修复后台写入批次从队列取走后待写入数误报为0，以及并行写入消费者可能使较旧进度覆盖新进度。没有降低SQLite FULL或结算outbox持久性，也没有延长测试drain时限。
- 增补有价/无价各960真实HTTP请求的最终日志、逐尝试财务账本、预占与outbox守恒断言；响应已结束与后台日志完成分开观察，不能把瞬时处理中数量当作最终漏账。朋友环境的截图结果尚无同版本原始用例，不能声称已原样复现。
- 增补Chat/Responses原生与桥接HTTP交叉矩阵、字段处理表和fallback逻辑图。统一用户与点选策略现已进入上述第一阶段实现；月套餐、累计 Token 权益及自定义探针仍仅方案。

### 服务商渠道、模型与原生参数

- 增加稳定 ID 的服务商父层，原渠道作为独立连接保留；凭据、协议、OAuth 绑定、并发、价格、fallback、VKey 来源范围和历史继续引用原连接 ID。支持未分组连接明确归属，不根据域名或名称自动合并。本轮六组是配置方案，不是硬编码数量限制。
- 增加连接模型非破坏启停及指定多连接范围的原子开关；停用保留上游映射、视觉能力与字段配置。模型页默认汇总公开、启用、可路由项，停用项和兼容隐藏项可显式查看/恢复。
- 标准 GPT 展示使用 `gpt-6.1-sol`、`gpt-6-luna`、`gpt-5.6-luna`，以授权账号目录为准。旧十个档位别名可保持隐藏兼容，显式请求及历史不被删除，不按后缀自动改名。
- 从普通目录及 OAuth 官方目录读取实际推理 levels/default/source，新增模型缺缓存时只获取元数据。boolean 支持不推断档位；未知可由操作者明确人工确认。每逻辑模型默认档位与模型名分离，客户端原生参数优先。
- Chat↔Responses 处理可表示的 `reasoning.effort` / `reasoning_effort` 与 `service_tier` 请求字段。目录声明不等于推理实测或全部跨协议兼容；签名、加密与不透明推理仍受显式限制。
- 固定旧视觉检测的持久指纹合同：服务商分组和新增模型开关不会误清已有退避状态；真实来源、上游映射或视觉能力改变仍使指纹失效。
- 修复手机表格字段标签、公开计数包含兼容隐藏项、连接保存后父服务商状态未更新及已归属连接显示假“未分组”选择框的问题。

### 账号登录与控制台

- 独立管理员/普通面板账号使用账号密码与同源 HttpOnly cookie。既有管理员原哈希迁入，初始名 admin；本人修改登录名或密码须确认当前密码并撤销全部会话，旧凭据失效。
- 当前主流程统一创建用户与登录，普通用户可自助管理 Key 和用量；早期独立账号/手动绑定接口保留兼容，不作为主界面操作路径。root 不能通过普通用户入口被禁用或绕过当前密码重置。
- 首次设置保留 Gateway Key 保存确认步骤，不将登录 secret 写入 localStorage；修复可选显示名留空被错误提交的问题。
- 更新登录、本人门户和共享控制台外壳，支持桌面/手机、浅深色、可见焦点、自动填充和关联错误；不声称已全面重设计业务页或完成全设备无障碍审计。

### 已有网关与账务能力汇总

- 多 API 用户、多 VKey、子密钥/祖先权限与配额、付费来源控制、预算、版本化 token/request 价格及持久逐尝试账本。原子预占与结算 outbox 支持恢复；未知用量/未定价保持未知，供应商发票另行对账。
- 逻辑模型有序 fallback、受限重试、冷却、并发与取消处理。流式提交前可切换允许来源，提交后不重放工具或输出。
- 原生 Chat / Responses / Messages、受限文本/客户端函数工具转换、向量与重排；显式来源能力约束图像、原生内联语音及不透明状态。
- 独立 DeepSeek Search/Fetch 与按次入账；独立 OpenAI OAuth 注册、加密凭据轮换、目录与订阅来源。OAuth 预览有独立参数限制，不等同普通 API Key 或任意客户端完整兼容。
- 真实指标、运行进度、分组明细与账务看板；完整成本趋势图、通用 BI 或多实例共享配额不在现有交付声明内。

### 验证与部署状态

本分支已实现以上功能。服务商/档位改造已有隔离目录、HTTP 与浏览器行为验证；有限真实 DeepSeek Search/Fetch、原生 CLI 及 OpenAI OAuth/指定转换路径的历史验收，不被扩大为全部供应商、模型、参数或客户端功能均通过。具体合同见 [服务商渠道](docs/provider-channels.md)、[账号](docs/account-login.md)、[协议](docs/protocols.md)、[Search/Fetch](docs/deepseek-search-fetch.md) 与 [OAuth](docs/openai-oauth.md)。

生产验收状态见[公开验收状态与边界](docs/acceptance-status.md)；以最终精确提交 CI、配套构建资产和部署读回为准。本日志不记录临时运维流水，不把实现、合成测试或旧版本测试数量当作本轮上线证明。

---

English readers: this first fork distribution adds explicit provider groups with preserved connection identities, non-destructive model switches, native reasoning metadata/defaults, standard model names with explicitly hidden compatibility aliases, and account/password cookie login with a scoped user portal. Existing VKey, fallback, durable accounting, protocol and standalone tool features remain subject to their documented limits. Catalog capabilities are declarations, not paid inference tests; limited real-provider/client acceptance is not universal compatibility. Production acceptance is tracked in the [public status](docs/acceptance-status.md), and Cargo remains 0.34.0.
