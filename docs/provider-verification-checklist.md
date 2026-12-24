# 模型兼容核实清单

## v0.34.0-qiwolf.42 网关故障处理、计费与管理面板

2026-12-24，服务端与 Web 已部署源码 `aa98f05`，主分支 CI 通过。切换时 1 次新请求收到 503，后续仍观察到间歇性 Responses 502。[生产验收记录](acceptance/2026-12-24-qiwolf42-production/README.md)。

| 能力 | 本版证据与范围 |
|---|---|
| 原生 Chat 流 | 本地 HTTP 模拟验证完整结束、工具调用中断、文本截断及已提交内容不重试。 |
| Responses 与共享路由 | 模拟混合协议目标，跳过不支持的候选后保留真实 503。400、429 分别覆盖换 Key 和换目标的四种组合。 |
| Embeddings、Rerank | 模拟普通批次缺行、重复、越界及指定 top_n 数量错误。保留单向量省略 index 的兼容路径。 |
| OpenAI 兼容图片 | 模拟 JSON 生成、multipart 编辑、按实际结果结算及快照失败。未调用真实付费图片模型。 |
| 真实来源，gpt-6-luna | 出口调整前后各验证一次 Responses 非流式和 Chat 流式，均成功。自然流量仍有连接和响应体读取失败，稳定性未完全验收。 |
| 真实来源，bge-m3-gpu01 与 bge-reranker-v2-m3-gpu01 | 分别验证双条向量与三选二重排。重排未报告用量，账本保留 unknown。 |
| 其他来源 | 其他供应商、模型和协议沿用下方原版本证据，不记为本次新测，未新增可用性限制。 |

[版本说明](releases/v0.34.0-qiwolf.42.md) · [验收状态](acceptance-status.md)

## v0.34.0-qiwolf.41 KEY 限流与渠道探测权限

| 检查项 | 证据与范围 |
| --- | --- |
| KEY 限流继承 | 先行生产补丁验证 RPM 清空、恢复、调高和读回，拒绝超过账号上限的值。隔离回归覆盖 TPM、最大并发和父 KEY 上限。 |
| 渠道参数探测 | 隔离回归覆盖正常探测、管理员会话失效及渠道配置变更。会话失效后保留原探测记录。 |
| 模型与供应方兼容性 | 沿用 [.40 发行收据](acceptance/2026-12-09-qiwolf40-release/README.md) 的证据。 |

北京时间 2026-12-09 21:09:46 正式发行。源码 `1ba3d4e5a26f`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf41-release/README.md)。[版本说明](releases/v0.34.0-qiwolf.41.md)。

## v0.34.0-qiwolf.40 自建 OpenAI 兼容图像上游与 KEY 模型权限

| 能力 | 证据与范围 |
| --- | --- |
| 自建 OpenAI 兼容图片渠道 | 合成上游用例覆盖 JSON 文生图、multipart 编辑、模型映射、鉴权与按渠道超时。先行生产补丁通过 Omni 渠道实测单张 1K、2K 文生图和单张 1K 编辑，实际读取 PNG 尺寸。其他自建来源需独立验证。 |
| 用户 KEY 的模型配置 | 先行生产补丁验证所有者编辑管理员代建、管理员修改过和委派的 KEY，检查保存后 Bearer 模型目录及越权拒绝。该验收未向上游发出模型调用。 |
| 千问 Token Plan 原生图像能力 | 沿用 .39 的真实供应方证据。[.39 发行收据](acceptance/2026-12-09-qiwolf39-release/README.md)。 |

北京时间 2026-12-09 19:30:12 正式发行。源码 `ea7a5382cfaf`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf40-release/README.md)。[版本说明](releases/v0.34.0-qiwolf.40.md)。

## v0.34.0-qiwolf.39 千问图像生成与编辑

| 能力 | 实测范围 |
| --- | --- |
| `qwen-image-3.0-pro` 文生图 | 先行生产补丁用千问 Token Plan 来源实际输出单张 1K、2K PNG |
| `qwen-image-3.0-pro` 图像编辑 | 先行生产补丁实测 1K 单张和三张参考图、2K 两张参考图，并核对账本输入和输出费用 |
| 计价选项与用量 | 先行生产读回两条路由和两个尺寸的自动结算范围，按已知图片计量结算 |
| 并发编辑 | 首轮并发两笔达到网关 150 秒上游等待上限，逐笔复测成功 |

北京时间 2026-12-09 10:04:07 正式发行。源码 `cbcffbd1cb84`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf39-release/README.md)。

## v0.34.0-qiwolf.38 千问文生图核实范围

| 能力 | 证据与范围 |
| --- | --- |
| Qwen Token Plan `qwen-image-3.0-pro` | 先行补丁经供应方原生生图接口实测单张 1024×1024 文生图并下载 PNG |
| TokenGo `POST /v1/images/generations` | 先行补丁实测 Bearer Key 经启用来源生成单张 1K 图片，下载 PNG，生产账本按 1 张扣费 |
| 计价选项 API | 先行补丁生产读回单张 1024×1024 文生图的自动结算范围 |
| 标准版、2K、多张和图生图 | 本版的生图接口范围为 Pro 版单张 1K 文生图 |

北京时间 2026-12-09 01:06:00 正式发行。源码 `1c54810880cb`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf38-release/README.md)。

## v0.34.0-qiwolf.36 核实范围（2026-12-01）

北京时间2026-12-01 01:18:01正式发行，源码`4c9eee68a600`、schema51。main CI为Rust1840通过/0失败/15忽略、Python13、WASM及5项规模门禁；九附件与隔离原生、合成50→51、离线/匿名容器验收通过。[完整收据](acceptance/2026-12-01-qiwolf36-release/README.md)。标签及包内文档保留构建快照，真实供应方和旧客户端的未验收范围保持明确。

- 图片输入按精确来源、凭据、原生协议、上游型号与实际图样核实；目录上架和同名型号不证明当前Key可看图。明确关闭视觉须经schema51持久保存，不由刷新目录或自动探测重新开启。已观察到部分中转文本成功而带图失败，以及Luna小图样本识别差异，不能推广成通用尺寸阈值。
- Responses自定义工具占位`output_item.added`不能单独确认成功；最终`output_item.done`或完成快照需有call_id、name及字符串input。仍需终结事件、错误和用量等既有校验；不是工具执行器。
- 千问只自动识别精确官方URL及已知Chat型号，保留人工档案、来源目录与配置优先级。Qwen3.8 answer-only与inclusive输出字段、Qwen4总输出及本地保守预留分别解释；已实测Token Plan冲突只用于对应端点/型号。
- 官方标准API、OAuth账户、中转及匿名目录不共享容量结论；目录context不等于独立input cap，价格/用量参考与本地预留不等于原生API字段上限。缺失保持未知，非文本任务不套Chat参数适用性。
- 公共参数按用户/Key授权候选汇总，各匿名来源保留差异；不得公开内部来源标识、URL、凭据或目标。客户端忽略扩展字段时需手工配置，不宣称所有客户端自动采用。

正式版源码/制品、隔离运行与迁移的实际核实范围见发行收据；不扩大当前账号、客户端或极限容量结论。

## 2026-11-30 全渠道模型参数覆盖

本轮补充按任务与协议区分的参数适用性、来源声明和目录嵌套字段解析。现场基线为29个启用渠道、32个路由模型、96条规格；千问之外的未知参数仍需逐项核实，非文本任务不能统一显示为Chat参数未知。价格页的用量参考不作为输入或输出硬上限。

已部署运行补丁`a30f852a81f2`，schema51；build-test同步源码后完成构建与必要回归，日志和Linux/WASM制品已取回Mac。普通用户21模型的API/页面元数据一致；桌面1440与手机宽度390的20项参数场景通过，后续人工/声明上下文差异另6项通过；29项公网资源摘要与制品一致。渠道、映射、推理配置及凭据等11组配置摘要和andy账号授权保留，临时用户68—71及Key159—162已停用且无推理。 本节不继承此前真实模型推理/容量验收。官方文档、账户目录、匿名目录与运行时证据的边界见[专项记录](maintenance/model-parameter-coverage-20261130/README.md)，交付状态见[发布记录](releases/main-2026-11-30-model-parameter-coverage.md)。

## 2026-11-30 模型参数首屏入口修正

普通用户参数区移至连续明细前，提供首屏折叠区与直达按钮；管理员模型页补齐ⓘ。同21模型授权、100行合成账本下两宽度位置稳定，管理员6场景通过，已部署。原空账号验收遗漏与知识提交失败原因见[专项记录](maintenance/user-model-parameters-visibility-20261130/README.md)。

## 2026-11-30 用户模型参数与客户端 API

普通用户授权模型新增可悬浮/点击的参数入口；`/v1/models.model_parameters`与个人目录共用按授权候选汇总的参数，保留未知、模式与计数语义。必要回归、构建及普通用户API/6个页面场景、29个公网资源核对通过，已部署。生产验收见[专项记录](maintenance/user-model-parameters-20261130/README.md)。

## 2026-11-30 千问上下文与输出联动

补齐官方1M标称上下文、分模式输入与输出参数上界、保守总预留及原生控制优先级；保留来源与人工覆盖，不以价格参考值冒充能力。必要回归和Linux/WASM构建通过，已部署；最终11次来源请求、配置读回与页面检查通过，生产验收见[专项记录](maintenance/qwen-context-output-20261130/README.md)。

## 2026-11-30 千问新入口参数自动匹配运行补丁

精确识别千问官方新域名，为已知Chat型号补充有出处的推理档位，保留目录与人工配置优先级；Qwen4独立预算语义。build-test回归和Linux/WASM构建通过，现网配置、页面及12次合成调用验收通过，详见[专项记录](maintenance/qwen-auto-parameters-20261130/README.md)。未宣称图像生成、语音识别或未测账号调用已支持。

## v0.34.0-qiwolf.35 — 已正式发行（2026-11-20）

GitHub 于北京时间 01:46:53 公开本版。同提交主分支 CI 和发行工作流通过，九项公开附件通过摘要核对。本版验证账务看板折叠与 API Key 模型候选筛选。237 用量验收读取已有真实账目。build-test 的 Key 浏览器检查使用合成账户和模型目录，覆盖授权保存前后、新建与编辑、空授权与隐式全授权。237 生产管理员只读验证候选与已保存的模型授权一致。[Key 筛选的 237 收据](acceptance/2026-11-20-key-user-model-scope-deploy237/README.md) 供应商协议、模型能力和实际推理结论沿用下方各次专项验证。[版本说明](releases/v0.34.0-qiwolf.35.md) · [发行收据](acceptance/2026-11-20-qiwolf35-release/README.md) · [用量折叠的 237 收据](acceptance/2026-11-19-usage-model-collapse-deploy237/README.md)

## v0.34.0-qiwolf.34 — 已正式发行（2026-11-18）

GitHub 于北京时间 23:15:46 公开本版。九项附件与原生包、旧库升级、公开 WebAssembly、离线容器及匿名 OCI 镜像独立验收通过。真实模型调用的已核实范围见下方 237 记录。[.34 版本说明](releases/v0.34.0-qiwolf.34.md) · [.34 发行收据](acceptance/2026-11-18-qiwolf34-release/README.md)

## 2026-11-18 模型规格与真实调用

237 已部署 96 条官方模型规格、18 条别名索引和 19 条已核对的渠道差异。以原厂公布规格作默认值，OpenCode 和 Command Code 仅记录公开资料确认的差异。现有客户端 Key 调用 `GET /v1/models` 返回 200，模型可见范围保持为 7 个。生产返回的 `gpt-6-luna`、`gpt-6.1-sol`、`gpt-6.1-terra` 均为上下文 1,050,000、输入参考 922,000、输出参考 128,000 Token。目录及接口读回里的用量参考值未经容量压测。

在 237 上，来源 66 使用 OpenAI 官方 API Key，同时支持原生 Chat 和 Responses。DSH 通过别名 `Codex-gpt-6.2-sol` 对 GPT-6.2 Sol 发出一次原生 Responses 调用，在 `medium` 推理档位完成一轮工具调用、工具结果回传和最终输出，工具结果零重试。该记录仅覆盖这个来源、型号、协议和档位，本轮未新增 OAuth 生产调用核验。页面中验证的 `gpt-6.1-sol` 与 `gpt-6-luna` 是别名保存和读回样本。[主分支更新说明](releases/main-2026-11-18.md) · [237 实际验收](acceptance/2026-11-18-model-specifications-deploy237/README.md)

2026-11-14 连续滚动更新仅调整四处Web列表及导航，没有新增供应商或真实模型调用验收，详见[专项记录](maintenance/infinite-scroll-20261114/README.md)。

## v0.34.0-qiwolf.33 — 已正式发行（2026-11-14）

普通用户 Key 独立入口及离页异步取消，程序版本同步更新。[版本说明](releases/v0.34.0-qiwolf.33.md)、[发行收据](acceptance/2026-11-14-qiwolf33-release/README.md)。精确源码390c9ad的main CI通过Rust1779/0/15、Python13与WASM；九附件digest、828包内文档及原生/容器/公开WASM76项验收通过。历史专项回归分开引用，未新增供应商真实模型测试或生产部署。

2026-11-14 普通用户 Key 入口后续修复已上线：新增独立导航、直达和离页异步取消；复用官方.32服务端/CLI，来源、路由、价格及权限保持。此项仅验证Key界面/角色和部署身份，没有新增真实模型能力测试，不能延伸现有供应商验收范围。见[修复收据](maintenance/personal-key-entry-20261114/README.md)。

## v0.34.0-qiwolf.32：已正式发行，公开产物独立验收通过

本版包含 qiwolf.31 之后的用量与币种统计、三类价格版本管理、来源目录上限发现、取消全部本地金额门槛与会话锁源、手机价格及菜单修复。[版本范围](releases/v0.34.0-qiwolf.32.md)逐项区分先前专项覆盖与本版新测。正式源码 `4ab9085fcb758038d3a02c6de031dec4e659b612` 的 [main CI](https://github.com/qiwolf/tokengo/actions/runs/43556308521) 通过 Rust1778通过/0失败/15忽略、Python13、WASM 及五项显式规模门禁，重叠不累加；[发行流程](https://github.com/qiwolf/tokengo/actions/runs/43557334653) 成功，[正式 Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.32) 于 2026-11-14 04:50:41 UTC 公开九项资产。

九项公开资产均完成匿名下载及官方 size/digest 核对，全部 813 份 tag 文档、manifest/schema47 和 SQL43–47 一致；原生 CLI/WASM、Key 加密与重启，离线及匿名 GHCR 同镜像、容器重启与同卷重建通过。Compose 仅 config，公开 QA 未访问生产、未调用真实模型、未重做浏览器交互；此前浏览器 168 项检查单列，不是本次公开资产新测。标签/包内文档保留准备快照，main 与 Release 正文补最终状态，不移动标签。见[完整发行收据](acceptance/2026-11-14-qiwolf32-release/README.md)。

已有[发现上限](maintenance/model-limits-discovery-20261114/README.md)、[预算/锁源取消](maintenance/no-local-budget-20261114/README.md)及[移动端](maintenance/mobile-layout-20261114/README.md)收据分别记录其源码、生产读回与边界。目录数据是供应方声明，不是付费模型实测；移动端是实际 WASM 的 Chromium/WebKit 覆盖，不是真机 Safari。旧日期条目中的金额预算、会话pin及账号粘性合同已被替代，历史当时事实保留。

## 2026-11-14 模型价格管理

三类价格支持修改、停用/启用与删除归档，历史价格和账目保留。build-test服务端676、Web216、真实WASM交互44项通过；生产状态见[收据](maintenance/price-lifecycle-20261114/README.md)。

## 2026-11-14 修正：计费预占与来源切换

输入字节预占、来源token窗口、实际usage分别处理。生产相同长请求DeepSeek fallback及Sol均完整输出；DeepSeek实际落主帐号56，Sol落64。没有据此宣称所有前置候选均完成上游调用；DeepSeek主帐号未定价仍如实为unpriced。见[收据](maintenance/billing-reservation-fallback-20261114/README.md)。

## 2026-11-13 后续修正：模型计价类型与参数

价格表单按已配置用途和具体来源切换，参数自动读取与缺项补填有隔离 HTTP／真实 WASM 浏览器证据。本轮不增加任何原厂模型能力或账单实测；TTS、图像、视频仍仅价格配置，对应生成接口自动计量／结算尚未实施。见[验收收据](maintenance/model-pricing-auto-20261113/README.md)。


## 2026-11-13 后续修正：用量口径与时间筛选

237 统计完整纳入 USD／CNY 调用，显示金额自动换算人民币，不再以币种筛掉调用；日期及可选时刻、实际来源分组和悬停修复已复核。本轮没有新增原厂模型调用、ASR账单或能力验证；规模性能限制另有明确记录。见[修正收据](maintenance/usage-corrections-20261113/README.md)。


## 2026-11-13 专项：用量看板与人民币／单位计价（指定生产补丁）

237服务端和Web已升级至schema47，既有来源、权限、路由及容量补丁保留。ASR音频计量、JSON报告／媒体测量及结算仅有build-test模拟HTTP与数据库证据；生产核实了人民币／美元查询、自然业务账目、模型分析及价格表单，没有调用真实上游ASR或确认供应商账单。字符／字节／图片／视频只有价格及核心结算，对应接口自动计量尚未实施。原有模型能力证据保持原日期与范围。见[部署收据](maintenance/billing-deploy237-20261113/README.md)。


## 2026-11-12 专项：会话路由隔离（生产服务端补丁，未公开发版）

旧原生会话的来源绑定保留，续聊结果不写全局模型路由。build-test模拟HTTP覆盖JSON/SSE、显式/匿名历史及成功/失败；server/shared1460通过、0未解决失败、15项既有忽略，4项部署流程测试通过。私有server补丁已部署；真实旧备用会话JSON/SSE续聊及全局路由状态不变已验证；新Sol请求先试AIFAST后因连接超时正常回退，真实首选恢复仍未验收；见[维护记录](maintenance/session-route-isolation-20261112/README.md)。本轮不新增推理档位、工具、图像或所有协议的原厂能力结论，qiwolf.31公开资产及历史证据保持原范围。


## 2026-11-07 增量：v0.34.0-qiwolf.31（已正式发行，公开验收于11-08完成）

Cargo0.34.0/schema45保持。此次新增的是本地繁忙后备失败分支回归与指定部署的重排来源分配验证；不将配套补丁证据冒充正式发行包CI、公开资产或新增全模型能力验收。

|项|已确认依据|当前边界|
|---|---|---|
|程序与隔离回归|配套源码`21953eee5bb0e02e8865f2d92e2ea0da14794e1f`在build-test定向685通过/4忽略、Linux release构建通过；旧实现复现失败，修复后渠道/凭据两种busy gate、三个单节点目标优先级、云端失败不回排与cloud-primary原等待均有回归；另三项配置事务测试通过|重叠结果不与此前全量检查相加；不是新正式发行CI或所有平台构建证明|
|指定共享入口真实来源|`bge-reranker-v2-m3-fallback`六次完整300合成候选均200，各一个真实attempt；两次空闲命中首选本地，四请求并发时两个本地各一笔、硅基流动两笔，繁忙跳过不记伪attempt|只覆盖已授权共享入口及现有真实来源；底层模型公开权限、价格与用户权限未扩大；安装包不会自动应用这组配置|
|BGE直接来源并发|同caller直接调用两个本地F16 BGE服务与硅基流动普通`BAAI/bge-reranker-v2-m3`，每请求300、并发1/2/4各三轮；63次计时与三次预热均200，全部返回300个唯一有效索引、有限降序分数，无429、自动重试0|未经网关数据面；不包含Pro、更高并发、真实业务质量或长期p95/p99；GPU共享负载限制保留；云端21次计时均超过3秒|
|既有质量与能力|此前BGE分词、窗口和排序质量证据保留原日期、输入集与部署范围；qiwolf.30及更早其他厂商/型号/协议证据继续按下方原记录引用|当前完整性/首位核对不等于重做既有质量集，也不覆盖工具、strict、多轮或其他协议|
|正式发布与公开产物|精确源码`5f6d669f01ad23c76ebc053d3773fa014ac52247`的[main CI](https://github.com/qiwolf/tokengo/actions/runs/42386623068)通过Rust1641/0/15、Python13、WASM及5项规模门禁；[发行流程](https://github.com/qiwolf/tokengo/actions/runs/42388000597)成功，9资产匿名digest、原生Key/重启、匿名GHCR与容器同卷重建独立验收通过|公开QA未访问生产、未调用模型、未做浏览器行为或Compose部署（仅config）；正式包已完成生产切换和实际来源读回；tag/包内准备快照保留，后补见[发行收据](acceptance/2026-11-07-qiwolf31-release/README.md)|

公开摘要：[维护记录](maintenance/rerank-priority-20261107/README.md)、[版本说明](releases/v0.34.0-qiwolf.31.md)。以下历史版本保持原日期与边界，不冒称本版重新验收。

## 2026-11-07 增量：v0.34.0-qiwolf.30（已正式发行，公开产物独立验收通过）

本轮发布内容为查询性能、历史对象筛选与回归门禁，Cargo版本仍为0.34.0，schema44→45。正式公开源码为`97c77379df0d973c3c1a15b6c0a06b6e35f10b32`，公开下载包已独立验收通过；生产配套构建及先行页面验收与公开CI产物分别标识。

|项|已确认依据|当前边界|
|---|---|---|
|查询与统计|最近窗口以时间索引驱动、模型累计按请求及规范化名称去重增量刷新、请求内对象目录复用、历史渠道按distinct范围seek读取最新快照；百万/10万宽历史及50万单owner专项通过|静态SQL位置是审计索引，不等于所有SQL、过滤组合或配置规模都逐一实测；精确长窗统计仍随命中行数线性增长|
|账务与权限语义|当前有效/历史/全部账本的返回条数与下一页oracle、历史保存、晚到写刷新及既有权限回归通过；协议TTL分批清理与epoch防止旧proof复活|不缓存授权替代实时停用/撤销检查，不删历史换性能；百万协议满载及旧epoch/expired积压为合成数据库验收，不是原厂签名验收|
|构建与升级|build-test基础Rust workspace1636通过/0失败/15忽略、Python13通过；最终单文件delta的账务10项、目录、百万/10万及真实loopback HTTP并发通过；正式ELF与新旧ELF schema44→45升级/回退读写及晚写刷新通过|基础与delta按明确源码输入差异分层，重叠不相加；旧ELF兼容为隔离合成库演练，不称生产已实际回退；15项忽略不一概提升为已执行|
|生产数据与页面|备份校验、离线迁移逐原业务列投影哈希守恒、配置及既有Web/CLI一致；Chrome暖SPA切页91响应全部200；模型12样本81.9—826.5ms、有效账本60.2—70.5ms、历史384.3ms、24h统计204.6—298.8ms|模型峰值与7天统计并发，仍有共享锁等待；不是所有接口始终低于300ms。维护期间有503及数分钟离线检查，不是零停机；前后自然负载观察不作受控提速倍数|
|容量边界|50万owner管理员长窗最大998.743ms；十倍配置560用户/1330Key/350渠道另有记录，managed-users最大304.377ms|长窗接近1秒门槛，十倍配置为record-only且已超过300ms参考线；不声称任意更大数据量、长期自然流量或冷首开均达标|
|模型来源与能力|既有真实来源、模拟上游/SDK及未充分验收项继续沿用qiwolf.29及下方历史记录的原日期、型号、协议和账号范围|本轮没有新增原厂真实模型、strict强制、工具多轮、推理档位或签名材料验收；性能测试及普通调用成功不能替代这些缺口|
|精确公开CI|源码97c77379df0d的[main CI](https://github.com/qiwolf/tokengo/actions/runs/42363611185)成功：native Rust1638通过/0失败/15忽略、Python13及WASM通过；3项scale与2项百万容量专项通过|与build-test基础1636及各定向结果重叠不相加；源码/模拟/容量回归不提升为新增原厂能力验收|
|公开发行与独立运行|[发行流程](https://github.com/qiwolf/tokengo/actions/runs/42364375957)成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.30)于北京时间2026-11-07 18:48:03（UTC 10:48:03）公开9个资产；匿名下载官方digest、所有native校验和、包内文档、原生/容器Web逐字节与binary身份、Key加密及跨重启/同卷重建、GHCR匿名按digest真实拉取和offline双alias同镜像ID均通过|Compose只用空env-file执行config校验，未Compose up；公开WASM为静态身份核对，没有新增公开包浏览器或模型调用，生产91响应仍是先行配套构建证据|
|公开schema45与清理|SQL45parts/combined核对；migrate-only为62表，native/container正常运行63表，唯一动态表按发行源码DDL/列/FK核实；13索引、3dirty触发器、3派生表与epoch0通过；任务容器/卷及本轮新alias清理，旧对象保留|运行时动态表与离线迁移表数分别记录，不能把差异当作未核实；隔离公开QA未访问生产，不替代生产完整回退演练|

证据：[正式版本说明](releases/v0.34.0-qiwolf.30.md)、[公开验收收据](acceptance/2026-11-07-qiwolf30-release/README.md)、[结构化摘要](acceptance/2026-11-07-qiwolf30-release/evidence.json)及上述精确CI/发行流程。公开native包SHA256为`e67ecd885cf88719497ddbf5336757f30edeb194a6f4e190548ea3fb4666d7db`，GHCR匿名实拉digest为`sha256:20755b0b4ad992716f83c2075ecbb6b092207fc83e5eadbff5b86e6dee239a89`。不公开真实Key备注、请求ID、内部部署路径或原始截图。标签/包内文档保留构建快照，后补验收维护于main与Release页面，不移动已公开标签。以下qiwolf.29及更早记录保持原版本范围，不冒称本版重新验收原厂能力。

## 2026-11-04 增量：v0.34.0-qiwolf.29（生产gate后正式发行，公开验收通过）

|项|已确认依据|当前边界|
|---|---|---|
|管理员渠道显示|recent/detail/attempt采用供应商·Key原备注，透传服务名保留；生产合法管理员cookie实测recent/detail新label，按渠道另核一致|不改原名/备注/模型/连接ID，当前名不是历史快照，不把按渠道旁证说成特定付费来源recent见证|
|普通用户总览|独立owner账号API及安全DTO、本人三维/分页/详情，隔离A/B/admin真实Chrome九场景和API矩阵通过；生产匿名三端点401|未冒用生产普通用户登录；不把前端隐藏或管理员截图当owner过滤证据，不返回上游/其他用户字段|
|最后布局|5d仅usage-note class与专属CSS；新Web185/WASM186.71秒及桌面1470/窄屏600的24/16px文字对齐实测通过|server字节与权限逻辑输入不变，完整角色矩阵按此边界复用；新Web字节另验，不冒称与旧Web一致|
|迁移与本地|schema44仅owner索引，生产旧数据守恒；旧q28程序读写44合成库、server lib564/0/2、routes28、owner API7与新配套包通过|维护MAX43→44旧测试期待，保投影/NULL/历史守恒；原生按已核输入/字节缓存复用，不称生产回退已演练|
|正式CI/发行|[精确CI](https://github.com/qiwolf/tokengo/actions/runs/41836872266)Rust1603/0/9、Python13/WASM，[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41836871840)与9资产/GHCR/原生容器生命周期/清理通过|重叠不累加；公开fresh44/60表、owner索引及43/44 SQL/7字段另核，不把公开静态WASM当浏览器/owner行为实测|
|现有调用保护|最小本地BGE1024/CLIP512前后2+2实调HTTP200/业务/账本/响应hash与归因保持，0模型重试、0付费/额外UI推理|初始账本观察字段缺失与远端未启动错误均留证只读核查，不重发模型；无新原厂能力或历史0%成功率计数变更|

证据：[说明](releases/v0.34.0-qiwolf.29.md)、[安全收据](acceptance/2026-11-04-qiwolf29-release/README.md)、[结构化摘要](acceptance/2026-11-04-qiwolf29-release/evidence.json)。tag5d与最终后补docs分开；不公开真实Key备注、生产请求ID、内部拓扑/路径或原始截图。以下历史兼容证据继续保留原日期、版本与协议范围。

## 2026-11-04 增量：v0.34.0-qiwolf.28（生产验收后正式发行，公开产物独立验收通过）

|项|已确认依据|当前边界|
|---|---|---|
|透传详情|真实Chrome服务名及客户端/上游路径显示、历史缺值API/回归、普通LLM合同保持|服务名为当前元数据；不猜历史、不存query，内部账务分类保留|
|Key列表|owner-scoped额度批读、一次HTTP与说明对齐在真实会话核实；零/无限/冻结/停用/缺字段及跨用户隔离有回归|单次热态网络关键链约4.82s/8请求→57ms/1请求，不代表冷缓存/端到端/p95；实际Key和额度不改|
|迁移/构建|schema43仅两nullable无默认列、生产旧数据投影守恒、合成库旧q27程序读写43、build-test定向与全新配套构建通过|公开fresh43/60表和迁移包内合同另验；不称公开QA执行生产升级或生产回退演练|
|正式CI/发行|[精确CI](https://github.com/qiwolf/tokengo/actions/runs/41685780070)Rust1591/0/9、Python13/WASM，[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41685779973)及9资产/tag/digest/GHCR/原生容器独立验收通过|重复覆盖不累加；公开WASM静态身份与部署本地包真实浏览器证据分别记录|
|现有调用|升级前后6+6现有调用业务与账本通过，另2次CLIP仅作UI见证，共14实调、API零重试|无原厂新测，不外推全部型号/协议/工具/strict/多轮；历史0%成功率计数口径未改|

证据：[本版说明](releases/v0.34.0-qiwolf.28.md)、[安全收据](acceptance/2026-11-04-qiwolf28-release/README.md)、[结构化摘要](acceptance/2026-11-04-qiwolf28-release/evidence.json)。不公开真实Key备注、请求ID、内部路径/拓扑或原始截图；以下历史模型证据继续保留原日期、版本和协议范围。

## 2026-11-03 增量：v0.34.0-qiwolf.27（生产验收后正式发行，公开产物独立验收通过）

|项|已确认依据|当前边界|
|---|---|---|
|按渠道展示|独立display_label、归属一致的供应商/Key备注、透传保名、连接编号与说明及按模型维度独立已在真实UI核实|仍按连接ID分组，不合并共享Key连接；备注可能含模型名，不改保存值或原始日志/模型归因|
|定向与全量|build-test28路由/178 Web、新优化WASM和原生配套包通过；[精确CI](https://github.com/qiwolf/tokengo/actions/runs/41644499984)Rust1584/0/9、MinerU Python13及WASM通过|206定向与全量重复覆盖不相加，未重复build-test全量|
|生产现有调用|升级前后6项人脸/CLIP文本和图片/OCR/BGE/原有本地聊天均业务合同与账本通过|不是新原厂/全部型号、工具、strict、多轮或全部协议验收，透传既有成功率及历史0%口径未改|
|正式发行|[Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.27)于北京时间2026-11-03 21:39:55（UTC 2026-11-03T13:39:55Z）公开9资产；[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41644506211)和9资产/digest/包内身份、匿名GHCR实际拉取及原生容器生命周期独立验收通过|公开WASM仅静态检查，真实UI针对部署的build-test配套包；公开CI包与本地包分别记SHA|

证据：[实现记录](maintenance/provider-key-label-20261103/README.md)、[版本说明](releases/v0.34.0-qiwolf.27.md)、[发行与生产收据](acceptance/2026-11-03-qiwolf27-release/README.md)、[结构化摘要](acceptance/2026-11-03-qiwolf27-release/evidence.json)。不公开真实Key备注、生产账本ID、内部拓扑或原始遥测；以下历史原厂证据继续保留原日期/版本边界。

## 2026-11-03 增量：v0.34.0-qiwolf.26（已正式发行、公开产物独立验收及237配套部署通过）

|项|已确认依据|当前边界|
|---|---|---|
|透传名称与缺名|统计按全部transport读取真实名称，含停用服务；真实Chrome总览正确显示GPU03 CLIP/FACE，缺名不推断删除|当前元数据不是历史名称快照；LLM目录/权限不扩大，透传成功率口径未改|
|回归与构建|build-test26路由/177 Web及优化WASM通过；精确c939的GitHub全量Rust1581/0/9、MinerU Python13及WASM通过；本地原生打包校验及日志产物回收通过|203定向与全量重叠不累加；WASM按一致输入/28资产hash复用，不重复无关测试|
|237现有调用|升级前后6项合成调用均HTTP200/attempt200：Face1检测512维，CLIP文本/图片512维、OCR marker、BGE1024维、本地Qwen Chat非空stop|不是原厂付费模型或全部型号实测；不外推Responses、工具、strict、多轮或其他推理档位|
|公开发行|[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.26)于2026-11-03T12:49:41Z公开9资产；[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/41637257354)和[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41637262505)成功；9资产匿名下载/digest/包内manifest、GHCR匿名实际拉取及原生/容器/Key/Compose生命周期独立验收通过|公开WASM仅静态身份；真实浏览器验收针对237部署本地包，公开CI包与本地包分别记SHA；旧原厂证据保留原日期版本|

证据：[修复记录](maintenance/passthrough-label-20261103/README.md)、[版本说明](releases/v0.34.0-qiwolf.26.md)、[发行及237收据](acceptance/2026-11-03-qiwolf26-release/README.md)、[结构化摘要](acceptance/2026-11-03-qiwolf26-release/evidence.json)。以下q25及更早证据保持原日期、版本和适用范围。

## 2026-11-03 增量：v0.34.0-qiwolf.25（已正式发行，公开产物独立验收通过）

|项|已确认依据|当前边界|
|---|---|---|
|服务商预设与模型目录|OpenCode Go/按量、CommandGo、OpenDesign四预设及来源限定的OpenCode共享目录适配已交付；新建Go API凭据初始化独立User-Agent及稳定会话模板头，已有配置保留|预设不授予模型能力；此前只读目录和浏览器证据按原记录引用；Responses仍应传稳定显式会话ID，不扩展匿名会话规则|
|请求渠道可见性|recent/detail新增可空channel_name；虚拟入口失败切换、逻辑模型/上游别名、JSON/SSE成功与失败、删除渠道保留ID及安全日志均有合成上游回归|名称取当前渠道配置，不是历史名称快照；served_model仍指逻辑模型，上游别名见attempts及运行日志；历史文件日志不回填|
|先前定向与页面验证|build-test服务端定向751通过/2项原有忽略、Web176通过，release WASM构建成功；1440/390合成API浏览器通过，8张截图，无水平溢出及浏览器错误|该行751项为定向覆盖，不与后续完整workspace及此前预设238项重复累加；合成页面不是线上业务或原厂实测|
|精确源码与全量验证|源码`3368cd6a29d8`在build-test完整Rust1579/0/9、Python MinerU/部署/容器13/6/3通过；[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/41574671111)成功，Rust同为1579/0/9|GitHub与build-test及先前定向结果重复覆盖，不累加；本地原生构建尚在进行|
|真实来源与公开发行|[发行工作流](https://github.com/qiwolf/tokengo/actions/runs/41574711093)成功；[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.25)于2026-11-03T04:03:28Z公开9资产；Cargo0.34.0/schema42不变，无新原厂模型验收|9资产匿名下载/digest/包内校验、GHCR按digest实际拉取和原生/容器/Key/Compose生命周期独立验收通过，生产未升级；公开WASM仅核对静态身份，浏览器沿用d631011一致源码证据；OpenCode此前生成仍受月额度HTTP429阻塞，不外推生成/工具/参数|

证据：[预设原交付](maintenance/provider-presets-20261102/README.md)、[OpenCode现场记录及失败边界](maintenance/opencode-go-20261102/README.md)、[请求渠道交付](maintenance/request-channel-20261103/README.md)、[本轮定向验证摘要](maintenance/request-channel-20261103/validation.json)、[版本说明](releases/v0.34.0-qiwolf.25.md)、[本轮发行收据](acceptance/2026-11-03-qiwolf25-release/README.md)。以下历史版本保持原范围，不冒充本版新测。

## 2026-11-02 增量：v0.34.0-qiwolf.24（已正式发行及公开产物独立验收；237 来源 IP 配置已上线）

|项|已确认依据|当前边界|
|---|---|---|
|生产来源 IP 配置|237 Nginx 仅信任受控 VPS 的转发地址，公网健康请求在两层日志来源一致；公网伪造头及不可信直连检查、语法检查、平滑重载和服务健康通过|是反代配置验收，未新增应用可信代理规则；未单独取得新增公网模型请求数据库记录，未发起付费模型推理；历史请求不回写|
|测试维护|main 的 `0e393f8` 将行为截止与测试外层 watchdog 分开，既有 [CI 41200992060](https://github.com/qiwolf/tokengo/actions/runs/41200992060)通过|旧提交 CI 不代替本次精确发行提交、新包或生产整包验收；生产超时/回退逻辑未改|
|模型能力与真实厂商|继续沿用下方 qiwolf.23/qiwolf.22 的来源、精确型号、协议和认证范围|本次没有新增或重新实测模型能力，不扩大 none、工具、strict、历史状态或 SDK 支持范围|
|公开发行与部署|精确提交 main CI、发行工作流、9 公开资产和匿名 GHCR/原生/容器独立验收通过；Cargo0.34.0/schema42不变|本版真实厂商与模型推理仍沿用注明版本的历史证据；237 已上线 Nginx 配置不等于新版本程序整包升级|

证据：[237 现场记录](maintenance/source-ip-20261102/README.md)、[配置验收摘要](maintenance/source-ip-20261102/acceptance.json)、[来源 IP 指南](reverse-proxy-client-ip.md)、[本版说明](releases/v0.34.0-qiwolf.24.md)、[本轮发行收据](acceptance/2026-11-02-qiwolf24-release/README.md)。以下各版保留原日期和原范围，不冒称本版新测。

## 2026-10-29 增量：v0.34.0-qiwolf.23（已正式发行及生产部署，公开资产独立验收通过）

|项|已确认依据|当前边界|
|---|---|---|
|OpenAI OAuth、精确`gpt-6.1-terra`的`none`|当前账号目录HTTP200但不含none；同账号同出口直接Responses最小流式请求200/completed，reasoning_tokens=0；生产DSH Terra Default两个对应请求成功|只对已验证连接与来源身份补充，不推广到其他账号/接入/Sol、工具或多轮|
|自定义推理档位与默认|线上追加light/default light及覆盖high/default high一次保存；无效默认显示错误且数据库不变；临时连接清理、0模型请求；隔离浏览器另证明无效默认不发保存请求|人工追加/覆盖不标为上游实测；线上未捕获网络，不声称线上零HTTP；生产回滚未实际演练|
|构建与生产|精确源码5c6efa71da32完整Rust1570/0/9、Python13/6/3、native release及WASM check通过；同源码完整native+web冷备切换、程序/Web身份及配置保全核对通过|生产Web沿用既有WASM release产物，69个前端/共享文件一致；不与202项定向结果相加|
|公开发行|产品源码5c6efa71da32803c6624f91515c01b323bc26c72；[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40884046534)及[发行流程](https://github.com/qiwolf/tokengo/actions/runs/40884478643)成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.23)公开9资产|公开9资产匿名下载与digest/包内校验、GHCR按digest实际拉取、原生/容器及Key独立验收通过；公开WASM另核实静态身份，不冒称浏览器行为复测|

证据：[本轮验收收据](acceptance/2026-10-29-qiwolf23-release/README.md)、[来源限定修复](maintenance/terra-none-20261029/README.md)、[直接上游脱敏收据](maintenance/terra-none-20261029/upstream-receipt.json)、[UI隔离验证](maintenance/reasoning-ui-20261029/README.md)、[版本说明](releases/v0.34.0-qiwolf.23.md)。以下既有qiwolf.22记录保持历史范围，不冒充本版新测。

以下q22基线更新日期：2026-10-28。对应历史发行版：[v0.34.0-qiwolf.22](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.22)，产品源码 `f85eca9d67801a970ba93312a553da602deacea3`。

本清单区分真实来源调用、源码/模拟上游/SDK对照、未充分验收和尚未实施。20项核心工作实现及本次交付完成，不代表所有厂商、账号、型号和参数组合均已实测。未充分验收只标注，不据此停用现有可表达功能；真实权限、归属、明确转换开关及具体无法表达请求的校验继续有效。

## 1. 已用真实模型核实

|来源与精确型号|已核实范围|不能外推的范围|
|---|---|---|
|硅基流动 `Qwen/Qwen3.8-27B`|8次网关调用：Chat/Responses客户端，普通/流式，工具调用及结果续接，前导developer处理|供应商强制strict、其他Qwen型号、百炼官方接口|
|硅基流动 `deepseek-ai/DeepSeek-V4-Flash`|2次原生Chat JSON/SSE，前导角色适配、用量和单次结算|Responses、工具多轮、全部推理控制|
|硅基流动 `zai-org/GLM-5.2`|2次原生Chat JSON/SSE，前导角色适配、用量和单次结算|GLM官方接口、Coding Plan、工具及其他协议|
|硅基流动 `moonshotai/Kimi-K2.7-Code`|2次原生Chat JSON/SSE，前导角色适配、用量和单次结算|Kimi官方Responses、summary历史、工具多轮|
|DeepSeek官方，实际上游 `deepseek-flash`|237公网Chat和Responses客户端普通问答返回预期答案，完整终态、响应usage与账本一致；各1次上游尝试/1条终态账本、0遗留预占|这里的Responses由TokenGo转换为上游Chat，不能算官方原生 `/responses` 已实测|

DeepSeek角色对照：官方直接developer为422；相同单条控制经TokenGo适配后正确返回，支持角色改写生效。任意字面标识复述样本未全部通过，官方直连也出现改写/解释标识；该项仍未充分验收。普通问答通过不覆盖此未知，没有停用模型或Responses，没有为追求测试标识而改写模型答案。

证据：[第四批验收](acceptance/2026-10-28-provider-p1-batch4.md)、[发行及237收据](acceptance/2026-10-28-qiwolf22-release/README.md)、[结构化摘要](acceptance/2026-10-28-qiwolf22-release/evidence.json)。SF共14次网关验收，不将此前直接来源诊断或官方DeepSeek对照混作这14次，也不称其为全部供应商调用数。

## 2. 已完成源码、模拟上游或SDK核实

以下均已实现并有注明范围的测试证据；“已通过”不自动提升为原厂真实账号验收。

|核心项|已核实内容|仍缺少的真实核实|
|---|---|---|
|G01 输出预算|答案/总输出区分、最终出站计量、未知原生使用注明来源的本地估算；权限、额度及超额处理保留|百炼官方实际消耗；估算不是供应方硬上限|
|G02 签名/密文归属|JSON/SSE历史、错Key/会话/来源/代次、变造及跨协议负例|Gemini/Ark官方真实签名材料|
|G03 Ark版本边界|冲突显式记录、未知版本不借旧规则授予能力、合法原生接口保持可用|文档版本冲突仍未解决；真实滚动修订和签名合同未知|
|G04 工具strict|省略/true/false三态、schema保留、具体不可表示请求拒绝|供应商是否实际强制strict|
|G05 角色适配|精确来源/型号规则、文本/文本块、顺序/字段保留、失败不改原请求；真实范围见上表|未接入型号及全部原厂角色行为|
|G06 百炼workspace|六区域识别、近似域不误认、手工配置优先|真实workspace账号调用|
|G07 DeepSeek参数|Chat与原生Responses分线、关闭思考/工具组合、Beta strict端点边界|官方原生Responses与Beta strict真实调用|
|G08 百炼工具组合|thinking、required/named/parallel等按型号与模式处理，不静默降级|百炼真实账号/版本的对应组合|
|G09 Kimi Responses历史|完整output顺序、summary/密文区分、来源绑定、变造拒绝|官方账号真实多轮及原生失败返回|
|G10 用量|cache/reasoning子集不重复加总、缺项不伪造零、重复终态不重复计费、保留有界raw usage|供应商账单逐笔对账|
|G11/G13 GLM产品线/组合|公共API与Coding Plan分开，格式/工具/采样等交叉约束|官方各产品线真实工具流|
|G12 GLM中性元数据|request_id类型/范围、Messages命名空间、早/晚SSE trace；不把未知语义静默丢弃|官方GLM账号；SDK最终对象自动合并晚到扩展没有承诺|
|G14 Anthropic|精确型号/API版本、adaptive/legacy、预算/采样/强制工具组合|官方账号、真实签名思考及全部组合|
|G15/G16 MiniMax|默认思考差异，Chat split与Responses思考/工具历史和SSE转换；strict原值保留|官方账号、strict强制效果及全部方言|
|G17 Ollama/vLLM|身份声明/变更隔离、标准API采集、保存不联网、不自动授予能力|真实部署版本、template/parser/generation配置|
|G18 兼容矩阵/SDK|空工具数组、参数分片、重复/缺失usage、异常终态、截断JSON、流内错误；分块一致；OpenAI Python3.40.0的24对照和Anthropic Python2.3.0的3对照通过|所有厂商真实异常样本和全部客户端版本；SDK对照是合成loopback|
|G19 证据/字段处置|精确身份匹配、四层证据、实际转换/默认/校验/预算原子流水线、固定路径无秘密记录|未取得的文档原文hash和真实模型revision继续unknown|
|G20 诊断/探针/界面|用途与执行种类分开；读取/保存不联网；15秒截止、取消、stale、权限/脱敏；Chat/向量/重排专用探针走通合成上游、保存不执行、账本；焦点/关闭重开/四视口|真实OAuth、全部原厂诊断、真实向量/重排来源效果及排序质量|

对应[逐项审计](acceptance/2026-10-27-provider-core-audit.md)。最终源码CI：Rust1560通过、0失败、9忽略；MinerU Python13通过，WASM通过。受影响服务端699与Web171等定向结果与全量有重叠，不相加。

### CI中的9项忽略如何解释

- 两项6万条性能基准：本轮未列为已补验。
- SIGTERM子进程helper：由父测试调用，不是独立未测试的产品功能。
- 外部真实registry获取：本轮未列为通过；公开发行资产/镜像下载的通过不能替代它。
- 浏览器harness：已另行执行真实受控浏览器验收。
- 三个SF手动测试入口：Qwen8次及所选三型号各2次已另行执行；直接角色诊断另有收据，不把CI忽略等同于已执行。
- 真实云到GPU向量/重排回退：本轮未列为通过。

## 3. 已完成发行和237核实

- 同一发行提交的服务端、CLI与Web；9公开资产的大小、GitHub digest及包内校验和。
- GHCR匿名按digest拉取；原生/容器启动、重启/持久化及隔离Key生命周期。
- 237完整冷备和整包切换、运行程序身份、24静态资源本地/公网回读。
- 主密钥、环境、原unit、既有Key、路由和用户配置保留；公网普通问答、usage与对应终态账本。
- build-test日志及产物取回Mac；临时测试目录、凭据、进程、容器和卷按范围清理。
- 本地Git与GitHub同步；未修改DSH、AG/HS或其他客户端。

生产回滚仅切回程序/页面，不用旧整库覆盖新账务或会话。首次CT下载超时及后续同SHA公开包传输、原始失败样本均保留，详见[最终收据](acceptance/2026-10-28-qiwolf22-release/README.md)。

## 4. 资料核实仍有边界

研究覆盖20类来源、73条记录、71个唯一URL。55篇官方文档中50篇读到指定章节、4篇部分读取、1篇未取得正文；没有完整镜像全部原文。16个issue/PR核实了记录时状态，没有全部在真实供应方复现；关闭/合并不证明修复已发布或TokenGo已验收。原资料及缺口台账保留日期，不当作实时全量事实。

没有覆盖所有官方账号、模型版本、参数组合和客户端版本；无证据部分保持未核实。不得把托管模型成功外推原厂，把普通问答成功外推工具/strict/状态历史，把本地估算外推供应方硬cap。

## 5. 尚未实施的独立可选接入

|选项|新增接入范围|
|---|---|
|O01/G21|xAI|
|O02/G22|Mistral文本|
|O03/G23|Mistral connector|
|O04/G24|Cohere V2|
|O05/G25|OpenRouter|
|O06/G26|Gemini原生|
|O07/G27|Azure|
|O08/G28|Vertex|
|O09/G29|Bedrock|

这些是方案中的新增协议/执行器工作，当前未实施；不表示关闭这些厂商已有的兼容接口。

## 6. 每次版本更新的维护规则

1. 在用户已授权的版本更新/发布任务中，同步维护本清单、CHANGELOG、对应版本说明及验收状态；本清单与当次版本文档同批提交本地Git并一并推送GitHub。
2. 更新版本/源码/日期、受影响项、真实来源的精确型号/协议/模式、已核实/未核实/失败/未实施状态及证据链接。新增或修复能力须有对应范围，未补验不得改成已通过。
3. 沿用旧证据时注明原版本/源码、范围与沿用原因；相关代码/环境未变且已有必要检查通过时，不为更新表格重复整套测试，不冒充本版重新实测。
4. 发布前可写待验收；发布后补真实资产/运行/生产收据，再同步清单。保留历史版本记录和失败，不移动已发布标签来补文档。
5. 未充分验收只标注，不据此停用现有可表达功能；权限和具体无法表达请求仍校验。尚未实施不得写成“已实现但未测试”。
6. 单纯文档维护不自动触发新标签、重新打包或生产部署。

|版本|日期|记录|
|---|---|---|
|qiwolf.25|2026-11-03|已正式发行9资产；精确main CI/发行流程及build-test完整Rust1579/0/9、Python13/6/3通过；公开独立验收通过，本地原生/WASM发布构建、打包及校验均通过，全部日志和产物已取回Mac；无新原厂模型验收，生产未升级。|
|qiwolf.23|2026-10-29|Terra none及自定义推理设置已生产验收，精确main CI和正式发行成功；9资产已公开，独立验收通过。|
|qiwolf.22|2026-10-28|建立此持续维护清单；核心实现、分层验收、公开发行与237升级范围按上述收据记录；原厂/字面复述等未知继续保留。|
