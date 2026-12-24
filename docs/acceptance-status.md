# 功能与验收状态

## v0.34.0-qiwolf.42 网关故障处理、计费与管理面板

2026-12-24，服务端与 Web 已部署源码 `aa98f05`，主分支 CI 通过。切换时 1 次新请求收到 503，后续仍观察到间歇性 Responses 502。[生产验收记录](acceptance/2026-12-24-qiwolf42-production/README.md)。

修复基线 5065e4f 在隔离环境完成 100 个测试目标，1,860 项通过，15 项默认忽略。另跑 4 组优化构建性能测试与 7 组 Chromium 场景，覆盖 10 个页面及 1440、390、320 像素宽度。百万行全量分析约 6.76 秒，明细页可独立读取。性能数值仅代表本次合成负载。

通过本地模拟上游验证正常计费、快照失败、400 和 429 切换、混合协议 503、截断流、向量缺行与重排下标。真实上游实测范围见本次生产验收记录，未验收 Safari 和真机。[版本说明](releases/v0.34.0-qiwolf.42.md)

## v0.34.0-qiwolf.41 KEY 限流继承与渠道探测会话复核

先行生产补丁验证了 KEY 的 RPM 清空继承、恢复原值和调高后重新读取，超出账号上限被拒绝。同账号其他 KEY 的配置保持原值。隔离浏览器验证了保存后原有模型授权保持不变。

隔离测试验证了已撤销的网页管理员会话和旧式管理会话无法保存探测结果，原结果与审计记录保留。正常探测、渠道配置在途变更及审计失败时的回滚也有定向测试覆盖。

数据库 schema 52。北京时间 2026-12-09 21:09:46 正式发行。源码 `1ba3d4e5a26f`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf41-release/README.md)。[版本说明](releases/v0.34.0-qiwolf.41.md)。

## v0.34.0-qiwolf.40 KEY 模型权限与 OpenAI 兼容图像上游

先行生产补丁通过公网账户管理接口验证管理员代建、管理员修改过和委派 KEY 的模型保存与 Bearer 目录读回。超出账号授权返回 403。停用父 KEY 后，委派 KEY 失效。

自建 Omni 渠道的先行生产补丁完成 1K、2K 文生图及 1K 编辑，核对 PNG 像素尺寸。2K 使用按渠道配置的请求超时。第三方自建服务仍按各自协议与配置核实。

正式版使用 schema 52。北京时间 2026-12-09 19:30:12 正式发行。源码 `ea7a5382cfaf`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf40-release/README.md)。[版本说明](releases/v0.34.0-qiwolf.40.md)。

## v0.34.0-qiwolf.39 千问图像生成与编辑

先行生产补丁分别完成 1K、2K 文生图和图像编辑，生成 PNG 并核对真实账本。测试覆盖一张、两张、三张参考图。初次同发的两笔编辑在 150 秒上游超时，账本用量未知，逐笔复测成功。

北京时间 2026-12-09 10:04:07 正式发行。源码 `cbcffbd1cb84`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf39-release/README.md)。

## v0.34.0-qiwolf.38 千问 1K 文生图

先行生产补丁通过千问 Token Plan 原生接口和 TokenGo 公网接口分别生成一张 1024×1024 图片。生产账本核实输出一张，按该渠道配置成功结算。后续先行补丁的生产计价 API 读回 `automatic_settlement: true`，范围为单张 1024×1024 文生图。

北京时间 2026-12-09 01:06:00 正式发行。源码 `1c54810880cb`。主分支 CI、发行 CI 和九项公开附件核验通过。[发行收据](acceptance/2026-12-09-qiwolf38-release/README.md)。

## v0.34.0-qiwolf.36 正式发行与制品验收

本版汇总.35后20个开发提交，随后补齐版本/文档与CI合同修正；最终发行源码`4c9eee68a600`，包含原生视觉/Key设置、Responses自定义工具完成态、千问自动匹配和上下文输出、用户/管理/API参数与首屏入口、通用参数来源差异。schema50→51。旧补丁专项验收与本版发行验收分开，历史通过次数不跨源码重复累加。

| 验收层 | 状态与边界 |
| --- | --- |
| 视觉原生协议、Key独立设置及迁移 | 历史专项build-test和限定线上验收完成；视觉仍按精确来源、协议与样本确认 |
| Responses自定义工具完成态 | 历史build-test 681通过/4既有忽略、合成上游HTTP旧502→200及部署读回完成；未观察到新的Cyber Terra生产请求，新版精确CI与公开包已验证；该历史客户端生产工具流仍未复验 |
| 千问自动匹配与上下文输出 | 历史新建/别名回归及小请求线上验收完成；未测1M输入或最大输出极限 |
| 用户/管理/API参数、首屏与泛化 | 历史build-test、授权API、桌面/手机宽度页面及生产资源核对完成；不等于真机Safari或所有客户端自动应用 |
| .36精确源码CI、发行工作流与公开资产 | 已核实，具体范围见实际发行收据 |
| .36正式包/容器、升级与生产版本读回 | 隔离原生/容器及合成50→51已核实；生产正式包未部署，a30f852补丁身份独立 |

北京时间2026-12-01 01:18:01正式发行，源码`4c9eee68a600`、schema51。main CI为Rust1840通过/0失败/15忽略、Python13、WASM及5项规模门禁；九附件与隔离原生、合成50→51、离线/匿名容器验收通过。[完整收据](acceptance/2026-12-01-qiwolf36-release/README.md)。标签及包内文档保留构建快照，真实供应方和旧客户端的未验收范围保持明确。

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

用量模型列表折叠已用 237 的真实账目验收。API Key 模型候选筛选已通过 build-test 的 225 项前端单测、WASM 构建和 Chromium 合成账户回归。237 的 Key 候选从 31 项收至用户已授权的 18 项，未授权模型搜索结果为空。GitHub 于北京时间 01:46:53 公开本版。同提交主分支 CI 和发行工作流通过，九项公开附件通过摘要核对。[Key 筛选的 237 收据](acceptance/2026-11-20-key-user-model-scope-deploy237/README.md)[版本说明](releases/v0.34.0-qiwolf.35.md) · [发行收据](acceptance/2026-11-20-qiwolf35-release/README.md) · [用量折叠的 237 收据](acceptance/2026-11-19-usage-model-collapse-deploy237/README.md)

## 2026-11-19 模型分布折叠已在 237 验收

11 月 19 日验收时，237 的 Web 切换到 `6a2a19b`，服务端继续运行 `a6e3e85`。在管理员用量账本的真实当天数据上，右侧 9 项默认显示 4 项，可展开其余 5 项。1440px 视口下，图表说明下方空白由 280px 减至 17px。[237 上线收据](acceptance/2026-11-19-usage-model-collapse-deploy237/README.md)

## v0.34.0-qiwolf.34 — 已正式发行（2026-11-18）

GitHub 于北京时间 23:15:46 公开本版。九项附件与原生包、旧库升级、公开 WebAssembly、离线容器及匿名 OCI 镜像独立验收通过。237 专项验收对应下方列出的生产构建。[.34 版本说明](releases/v0.34.0-qiwolf.34.md) · [.34 发行收据](acceptance/2026-11-18-qiwolf34-release/README.md)

## 2026-11-18 模型规格、渠道配置与 Responses 已在 237 验收

模型规格目录和客户端发现接口已部署，数据库从 schema 47 升至 50。生产管理员页面验证了模型规格自动带入、渠道覆盖保存并读回，以及价格页面只读显示用量参考值。临时配置清理完成，44 条价格版本及 96 条官方规格核对一致。已有客户端 Key 从 `/v1/models` 读回原有可见的 7 个模型及相应规格。

11 月 18 日验收时，237 运行提交 `a6e3e85` 的服务端和 Web，实际 Web 制品与 build-test 产物一致。管理员页面通过三项检查。新渠道保存并读回原生 Responses，两个上游模型的独立别名在一次保存中提交，重新打开后两条映射均可读回。临时配置已清理，原有模型映射和业务配置保留。DSH 通过来源 66 的 OpenAI 官方 API Key，以 `Codex-gpt-6.2-sol` 在 `medium` 档位完成原生 Responses 工具往返，工具结果零重试。OAuth 生产调用和其他档位未纳入本轮验收。

专项收据记录主分支变更及 237 生产验收。[主分支更新说明](releases/main-2026-11-18.md) · [237 实际验收](acceptance/2026-11-18-model-specifications-deploy237/README.md)

2026-11-14 列表交互更新：四处游标列表改为向下连续加载、固定图标回到最新及错误图标重试，见[验证与上线记录](maintenance/infinite-scroll-20261114/README.md)。

## v0.34.0-qiwolf.33 — 已正式发行（2026-11-14）

普通用户 Key 独立入口及离页异步取消，程序版本同步更新。[版本说明](releases/v0.34.0-qiwolf.33.md)、[发行收据](acceptance/2026-11-14-qiwolf33-release/README.md)。精确源码390c9ad的main CI通过Rust1779/0/15、Python13与WASM；九附件digest、828包内文档及原生/容器/公开WASM76项验收通过。历史专项回归分开引用，未新增供应商真实模型测试或生产部署。

2026-11-14 后续线上修复：普通用户增加独立“API Key”导航及 `/ui/#keys`，不依赖用量成功。build-test226项、Chromium/WebKit桌面/手机68项和3个延迟响应回归通过，已实际切换官方.32运行时及新Web，schema47、原Key/ACL/配置/账目保留；这不改变.32正式标签或附件。见[上线收据](maintenance/personal-key-entry-20261114/README.md)。

## v0.34.0-qiwolf.32：已正式发行，公开产物独立验收通过

本版包含 qiwolf.31 之后的用量与币种统计、三类价格版本管理、来源目录上限发现、取消全部本地金额门槛与会话锁源、手机价格及菜单修复。[版本范围](releases/v0.34.0-qiwolf.32.md)逐项区分先前专项覆盖与本版新测。正式源码 `4ab9085fcb758038d3a02c6de031dec4e659b612` 的 [main CI](https://github.com/qiwolf/tokengo/actions/runs/43556308521) 通过 Rust1778通过/0失败/15忽略、Python13、WASM 及五项显式规模门禁，重叠不累加；[发行流程](https://github.com/qiwolf/tokengo/actions/runs/43557334653) 成功，[正式 Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.32) 于 2026-11-14 04:50:41 UTC 公开九项资产。

九项公开资产均完成匿名下载及官方 size/digest 核对，全部 813 份 tag 文档、manifest/schema47 和 SQL43–47 一致；原生 CLI/WASM、Key 加密与重启，离线及匿名 GHCR 同镜像、容器重启与同卷重建通过。Compose 仅 config，公开 QA 未访问生产、未调用真实模型、未重做浏览器交互；此前浏览器 168 项检查单列，不是本次公开资产新测。标签/包内文档保留准备快照，main 与 Release 正文补最终状态，不移动标签。见[完整发行收据](acceptance/2026-11-14-qiwolf32-release/README.md)。

已有[发现上限](maintenance/model-limits-discovery-20261114/README.md)、[预算/锁源取消](maintenance/no-local-budget-20261114/README.md)及[移动端](maintenance/mobile-layout-20261114/README.md)收据分别记录其源码、生产读回与边界。目录数据是供应方声明，不是付费模型实测；移动端是实际 WASM 的 Chromium/WebKit 覆盖，不是真机 Safari。旧日期条目中的金额预算、会话pin及账号粘性合同已被替代，历史当时事实保留。

## 2026-11-14 模型价格管理

三类价格支持修改、停用/启用与删除归档，历史价格和账目保留。build-test服务端676、Web216、真实WASM交互44项通过；生产状态见[收据](maintenance/price-lifecycle-20261114/README.md)。

## 2026-11-14 修正：计费预占与来源切换

build-test必要回归729通过/4既有忽略，部署流程4通过；00:07完成生产更新，两模型相同长请求由400恢复为200且完整流式输出，来源与账本已读回。见[收据](maintenance/billing-reservation-fallback-20261114/README.md)。

## 2026-11-13 后续修正：模型价格表单

自动读取模型参数，按模型用途切换 Token、时长、数量及按次字段；ASR 显式音频用途优先于保留的 Chat 执行类型。build-test 定向接口与真实 WASM 桌面／手机交互验证通过。生产部署、公开资源校验与浏览器连接边界见收据。见[验收收据](maintenance/model-pricing-auto-20261113/README.md)。


## 2026-11-13 后续修正：237 真实页面复核完成

Cyber 与 Andy 历史及新用量已合并，人民币自动换算、日期与时刻默认规则、实际来源分组及透明悬停通过生产管理员页面复核。此前“USD／CNY分开统计”的界面方案已被此轮替代。build-test定向功能与构建通过，50万条全历史低于1秒门禁仍失败，普通用户仅覆盖隔离浏览器角色。见[修正收据](maintenance/usage-corrections-20261113/README.md)。


## 2026-11-13 专项：用量看板与人民币计价已在237部署

服务端／Web配套升级，schema45→47；时间汇总、模型分析、筛选联动、模型优先价格入口和历史USD／新CNY分开统计已通过生产HTTPS管理员会话核对。既有自然调用恢复，配置、旧金额及测试清理结果保留。普通用户生产登录与真实ASR付费调用未覆盖；数量单位自动计量边界、3项既有协议断言冲突及冷备回退要求见[部署收据](maintenance/billing-deploy237-20261113/README.md)。本次没有公开发行。


## 2026-11-12 专项：旧会话与全局路由隔离

生产服务端补丁已部署，未公开发版。旧会话保留原来源，新会话继续模型优化及正常故障切换；已有来源绑定的续聊不写全局活动接入/回切/切换计数。build-test完整server/shared1460通过、0未解决失败、15项既有忽略，4项部署流程测试通过；首次OS24资源失败及续跑范围保留原始证据。Web/CLI、Key、模型设置与旧会话保留，Cargo0.34.0/schema45不变。真实旧备用会话普通/流式续聊及全局路由不变已验证；AIFAST连接超时导致新请求正常回退，真实首选恢复未验收；见[维护记录](maintenance/session-route-isolation-20261112/README.md)。


## 2026-11-07发行、11-08后补：v0.34.0-qiwolf.31 已正式发行，公开产物独立验收通过

配套补丁与指定部署的路由配置已上线；正式CI、GitHub Release和公开原生/容器资产独立验收已通过。正式包已完成生产切换和实际来源读回，不以先行配套补丁验收代替。Cargo0.34.0/schema45保持，不新增数据库迁移；安装发行包不会自动改变路由、节点参数或调用方超时。

程序修复限定为：跳过繁忙本地节点后已实际尝试后备来源，不再因后备失败而回头排本地；云端先失败、随后才遇繁忙本地的旧等待仍保留。配套源码`21953eee5bb0e02e8865f2d92e2ea0da14794e1f`在build-test定向685通过/4忽略、Linux release构建通过，三项配置事务测试通过；不与此前全量测试相加，不冒称新正式包CI通过。

已部署共享入口使用两个单节点本地alias和原硅基流动普通BGE模型组成ordered链。本地每source/credential并发1；六次真实合成300候选调用全部200，各有一个真实上游attempt，完整索引和有限分数通过。四请求同时到达时，本地各一笔、云端两笔，整组4.153秒；云端attempt在本地完成前已开始。忙跳过不记伪失败attempt，既有用户权限及价格不扩大。此为配套补丁及指定配置验收，不是发行包自动配置或真实业务质量验收。

统一caller另作63次真实服务并发对照，全部200、无429、零自动重试，未经过TokenGo数据面。硅基流动普通版21次响应均超过3秒；本地优先策略和并发吞吐不解决调用方3秒读超时。GPU节点共享负载、短合成输入与每档三轮限制见[维护记录](maintenance/rerank-priority-20261107/README.md)。历史质量、其他型号/协议/工具证据按原日期和版本沿用，见[持续核实清单](provider-verification-checklist.md)。

正式源码`5f6d669f01ad23c76ebc053d3773fa014ac52247`的[main CI](https://github.com/qiwolf/tokengo/actions/runs/42386623068)通过：native Rust1641/0/15、Python13、WASM及5项规模门禁；build-test完整Rust1641/0/15、Python13、部署合同9、容器合同3、clean source release打包及verify均通过。与配套定向或GitHub重叠检查不累加。[发行流程](https://github.com/qiwolf/tokengo/actions/runs/42388000597)成功，[Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.31)于北京时间2026-11-07 23:59:27公开9资产，独立QA于11-08完成。匿名下载长度/digest、包内校验与源码文档、schema45、原生Key加密/重启、匿名GHCR按digest拉取及offline别名、容器Key重启/同卷重建与清理通过。Compose仅config，未Compose部署；公开QA未访问生产、未推理、未执行浏览器行为。tag及包内文档保留发行准备快照，后补维护main与Release，不移动tag。

本版状态入口：[版本说明](releases/v0.34.0-qiwolf.31.md)、[发行收据](acceptance/2026-11-07-qiwolf31-release/README.md)。以下qiwolf.30及更早记录保留原范围。

**2026-11-07：v0.34.0-qiwolf.30 已正式发行，公开产物独立验收通过；生产配套构建已上线。** Cargo0.34.0保留，schema44→45。源码`97c77379df0d973c3c1a15b6c0a06b6e35f10b32`的[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/42363611185)成功：native Rust **1638通过、0失败、15忽略**，Python13、WASM及3项scale/2项百万容量专项通过，重叠不累加。[发行流程](https://github.com/qiwolf/tokengo/actions/runs/42364375957)成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.30)于北京时间18:48:03（UTC 10:48:03）公开9资产。配套构建修复最近窗口扫描、累计统计重算、对象目录重复查询和协议过期清理，保留历史账本、归一化重试去重、实时权限与额度口径。公开CI产物与生产配套构建分别标识。

build-test基础workspace **1636通过、0失败、15忽略**，Python13通过；百万/10万宽历史、50万单owner、当前与十倍配置、百万协议容量，以及真实loopback HTTP并发均有分层记录。最终仅账务历史目录查询delta另通过10项账务回归、目录及百万/10万门禁，标准ELF与实际新旧ELF升级/回退读写/晚写刷新通过；重叠结果不累加。生产备份、逐原业务列投影守恒及配置/Web/CLI一致性核验通过，Chrome暖SPA切页91响应全部200。模型接口12样本81.9—826.5ms，峰值与7天统计并发；有效账本60.2—70.5ms、历史账本384.3ms、24h统计204.6—298.8ms。维护期间有503与数分钟离线检查，不是零停机；这些前后自然负载观察不是受控提速倍数。50万owner长窗最大998.743ms接近1秒，十倍managed-users最大304.377ms为record-only扩展边界，不能说所有数据量均达标。

公开9资产匿名下载及官方digest/所有native校验和、包内文档、schema45parts/combined、原生与容器binary/Web逐hash、匿名owner401、Key加密与重启/同卷重建，以及GHCR匿名按digest真实pull和offline双alias一致性均通过；任务容器/卷和本轮新alias已清理，旧对象保留。离线migrate-only62表与运行态63表分别核对，唯一动态表按发行源码DDL/列/FK验证。**Compose仅执行config校验，未Compose up；公开QA未访问生产、未调用模型、未新做浏览器验收**，生产91响应仍为先行配套证据。见[版本说明](releases/v0.34.0-qiwolf.30.md)、[公开验收收据](acceptance/2026-11-07-qiwolf30-release/README.md)及[结构化摘要](acceptance/2026-11-07-qiwolf30-release/evidence.json)。

本次是性能与查询语义发行，**没有新增原厂真实模型能力验收**；qiwolf.29及更早的真实来源、模拟上游/SDK、未核实项继续保留原日期、型号、协议与账号范围，见[持续核实清单](provider-verification-checklist.md)。标签及包内文档保留构建快照，后补收据维护main与Release，不移动公开标签。

**2026-11-04：v0.34.0-qiwolf.29 已配套生产部署并正式发行，公开产物独立验收通过。** 管理员recent/detail统一供应商·Key备注、透传保名；普通用户独立owner总览提供本人调用与三维统计，不返回上游配置/备注/路径/原始错误。隔离A/B/admin真实cookie/Chrome九场景通过，5d只有class/CSS最后delta，Web185/新WASM及1470桌面/600窄屏文字对齐另验；生产使用已有合法管理员cookie核recent/detail，不冒用普通用户登录。schema43→44仅owner索引，旧请求/用户/Key/账务/迁移/env守恒；旧q28程序读写44合成库通过，不称生产回退演练。build-test server lib564/0/2、routes28、owner API7、Web185及配套包通过；[精确CI](https://github.com/qiwolf/tokengo/actions/runs/41836872266)Rust1603/0/9、Python13/WASM，[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41836871840)与9资产/GHCR/原生容器独立验收通过，重叠不累加。最小BGE/CLIP 2+2探针和匿名owner401通过，0付费见证/额外UI推理/模型重试；传输未启动与基线只读补证收据保留。公开WASM仅静态身份，无原厂能力或历史成功率口径变更。tag源码5d与最终后补docs分开，见[说明](releases/v0.34.0-qiwolf.29.md)与[安全收据](acceptance/2026-11-04-qiwolf29-release/README.md)。

**2026-11-04：v0.34.0-qiwolf.28 配套生产/真实UI与现有调用验收后正式发行，公开产物独立验收通过。** 透传详情显示当前服务名、真实双路径和历史未记录；Key列表额度一次返回、说明对齐。单次同会话热态网络关键链8请求/4.82秒→1请求/57毫秒，不外推冷缓存/端到端/p95。schema42→43仅增加两nullable列，旧请求投影/attempts/迁移/业务及配置保持；旧q27程序读写43另在合成库实测。build-test定向、最新整合WASM/原生包、生产6+6调用和额外2个UI见证通过；[精确CI](https://github.com/qiwolf/tokengo/actions/runs/41685780070)Rust1591/0/9、Python13/WASM及[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41685779973)、9公开资产/GHCR/原生容器生命周期独立验收通过，重叠不累加。公开WASM仅静态身份，真实Chrome针对部署本地包；调用/鉴权/账务分类、LLM模型归因及历史成功率口径未改，无新原厂实测。见[版本说明](releases/v0.34.0-qiwolf.28.md)与[安全收据](acceptance/2026-11-04-qiwolf28-release/README.md)。

**2026-11-03：v0.34.0-qiwolf.27 配套生产升级、真实UI及现有调用验收后已正式发行，公开产物独立验收通过。** 精确497ec366的[main CI](https://github.com/qiwolf/tokengo/actions/runs/41644499984)与[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41644506211)成功，9资产已公开。build-test28路由/178 Web、本轮新WASM和原生打包/校验通过，GitHub完整Rust1584/0/9/Python13/WASM通过，重叠不累加。总览按渠道使用供应商·Key原备注、透传保名、连接编号说明及按模型独立均在真实浏览器核实；升级后6项现有调用与账本通过。Cargo0.34/schema42不变，原名/备注/路由/auth/模型归因和成功率计数不改；公开WASM仅静态身份，原厂能力沿用历史范围。详见[版本说明](releases/v0.34.0-qiwolf.27.md)与[安全收据](acceptance/2026-11-03-qiwolf27-release/README.md)。

**2026-11-03：v0.34.0-qiwolf.26 已正式发行、公开产物独立验收通过，237配套程序和面板已升级。** 精确源码c939的[main CI](https://github.com/qiwolf/tokengo/actions/runs/41637257354)及[发行流程](https://github.com/qiwolf/tokengo/actions/runs/41637262505)成功，公开9资产。build-test定向26服务端/177 Web、原生/WASM配套构建/打包/校验通过，日志产物回Mac；GitHub完整Rust1581/0/9、MinerU Python13及WASM通过，重叠结果不累加。9公开资产匿名下载/digest/包内manifest、GHCR实际匿名按digest拉取及原生/容器/Key/Compose生命周期和清理通过。237冷备排空配套切换、配置/schema/资源hash、真实Chrome名称和6项现有本地模型/透传调用通过。Cargo0.34/schema42不变；成功率口径未改，无新增原厂兼容矩阵、工具或多轮验收。公开WASM仅静态身份检查；线上Chrome针对部署的build-test配套包。详见[版本说明](releases/v0.34.0-qiwolf.26.md)和[发行与237收据](acceptance/2026-11-03-qiwolf26-release/README.md)。

**2026-11-03：v0.34.0-qiwolf.25 已正式发行，公开资产独立验收通过。** 发行源码`3368cd6a29d87b76ec0d206f57be5e3440e952d4`的[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/41574671111)和[发行工作流](https://github.com/qiwolf/tokengo/actions/runs/41574711093)成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.25)于2026-11-03T04:03:28Z公开9资产。build-test完整Rust workspace1579通过/0失败/9忽略，Python MinerU/部署/容器分别13/6/3项通过；GitHub Rust同为1579/0/9，不与build-test或先前定向751服务端/176 Web结果累加。release WASM构建和1440/390合成API浏览器已通过；9公开资产匿名下载及GitHub digest/包内校验、GHCR实际按digest匿名拉取、原生/容器Key与fresh schema42、Compose无.env/nonroot/只读、重启/同卷重建和清理均通过。公开WASM仅检查静态身份，浏览器行为沿用相对d631011前端/共享源码无差异的先前证据；本地原生/WASM发布构建、打包及校验均通过，全部日志和产物已取回Mac，生产未升级。本版包含服务商预设、OpenCode目录/新建Go会话头，以及请求实际渠道/模型归因；Cargo0.34.0/schema42不变，无新原厂模型验收。历史证据保留原日期/版本与HTTP429等边界，见[版本说明](releases/v0.34.0-qiwolf.25.md)、[请求渠道定向验证](maintenance/request-channel-20261103/README.md)及[本轮发行收据](acceptance/2026-11-03-qiwolf25-release/README.md)。

**2026-11-02：v0.34.0-qiwolf.24 已正式发行，公开资产独立验收通过；237 来源 IP 配置已上线。** 237 的内网 Nginx 已改为仅从明确受信任的 VPS 来源恢复 `X-Real-IP`，再覆盖转发给 TokenGo 的两个来源头。公网健康请求的 VPS/237 来源一致，公网和不可信直连伪造头检查通过；Nginx 语法、重载与服务健康正常。没有改应用取 IP 逻辑、历史请求或数据库，没有为本项生成付费模型调用；新增公网模型请求的数据库记录未独立验收。配置实测见[现场记录](maintenance/source-ip-20261102/README.md)，新包精确 CI、发布与公开产物验收已通过，见[本轮发行收据](acceptance/2026-11-02-qiwolf24-release/README.md)。既有模型能力沿用注明版本的历史证据，不当作本次新测。更新程序不会自动修改反代，部署要求见[来源 IP 指南](reverse-proxy-client-ip.md)。

**2026-10-31：main 测试时序修复已通过完整 Rust 持续集成（CI），用户确认不重新发版，线上继续使用 v0.34.0-qiwolf.23。** 测试修复提交 `0e393f8be1f9eba9e28aa30183fc0252ca0ab2bf` 的 [Rust CI](https://github.com/qiwolf/tokengo/actions/runs/41200992060) 首次运行成功，完整工作区、MinerU 客户端与 Web WASM 检查通过，`error_response.rs` 11/11 通过。本次仅涉及测试和记录，未改产品业务代码、生产配置或依赖；未重新发版或部署，qiwolf.23 标签、9 个发行资产和既有发行验收结论不变。详见[调查与处理记录](maintenance/ci-error-response-20261031/README.md)。

**2026-10-29：v0.34.0-qiwolf.23 已正式发行并生产部署，公开资产独立验收通过。** 源码`5c6efa71da32`的Terra `none`来源限定修复与自定义推理档位UI已整包上线；DSH Terra Default、线上追加/覆盖及档位与默认一次保存、无效默认拒绝和临时对象清理通过。build-test完整Rust1570通过/0失败/9忽略，Python三组13/6/3、native release及WASM check通过；Web产物沿用有源码一致性证明的既有WASM release构建。[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40884046534)与[发行流程](https://github.com/qiwolf/tokengo/actions/runs/40884478643)均成功，[正式Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.23)于2026-10-29T13:53:57Z公开9个资产；公开9资产下载、匿名GHCR及原生/容器独立验收通过。见[版本说明](releases/v0.34.0-qiwolf.23.md)与[本轮收据](acceptance/2026-10-29-qiwolf23-release/README.md)。

历史正式版 **[v0.34.0-qiwolf.22](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.22)**，发行源码`f85eca9d6780`，Cargo0.34.0/schema42。精确main CI Rust1560通过/0失败/9忽略、Python13及WASM通过；9公开资产、匿名GHCR、原生/容器和Key生命周期独立验收通过。237已完整冷备并整包升级，公网Chat/Responses普通问答及账务通过。真实来源、模拟、未充分验收及未实施项见[持续核实清单](provider-verification-checklist.md)和[发行收据](acceptance/2026-10-28-qiwolf22-release/README.md)；未充分验收不作为停用现有可表达功能的条件。

历史正式版 **[v0.34.0-qiwolf.21](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.21)**，发行源码`153c9db127c3`，Cargo0.34.0/schema42。完整CI1398/0/5及正式发行流程成功；9个公开资产、匿名GHCR拉取与原生/容器独立运行及Key生命周期验收通过。私有Web更新不等于生产完整包升级，本轮未部署完整生产包。详见[发行收据](acceptance/2026-10-27-qiwolf21-release/README.md)。

历史正式版 **[v0.34.0-qiwolf.20](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.20)**，发行源码`8ea6c37b3a62`，Cargo0.34.0/schema42。完整CI1393通过/0失败/5忽略，正式发行与公开9资产、GHCR匿名拉取、配套原生/容器及Key生命周期独立验收通过。生产私有修复构建与完整公开包分别标识，详见[发行收据](acceptance/2026-10-26-qiwolf20-release/README.md)。

历史公开版 **[v0.34.0-qiwolf.19](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.19)**，发行源码`9a2276d96f6a`，Cargo0.34.0/schema41。管理页面性能、兼容诊断与正常调用分离及路由配置文档见[版本说明](releases/v0.34.0-qiwolf.19.md)和[发行收据](acceptance/2026-10-26-qiwolf19-release/README.md)。

历史正式版 **[v0.34.0-qiwolf.18](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.18)**，发行源码`1b672c8d34ca`，Cargo0.34.0/schema41。完整新建渠道、公开客户端设备OAuth、参数合同与分层HTTP(S)代理已随同一源码发行；[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40181428585)和[发布流程](https://github.com/qiwolf/tokengo/actions/runs/40182556647)成功，9个公开资产及GHCR、配套原生/容器与Key生命周期独立验收通过。build-test完整工作区Rust **1345通过、0失败、3忽略**；Python分别python-container 3项、python-deploy 6项、python-mineru 13项，不与历史定向687项或重复覆盖累加。真实用户授权完成、令牌刷新和真实模型调用仍须逐账号验收。见[版本说明](releases/v0.34.0-qiwolf.18.md)及[发行收据](acceptance/2026-10-25-qiwolf18-release/README.md)。标签快照不移动，后补结果维护于main与Release页面。

2026-10-25另完成[首页、双语指南与84秒介绍视频更新](acceptance/2026-10-25-docs-video/README.md)，产品仍以q18为基线；本次文档和媒体更新不移动公开标签，也不重新打包已发布资产。

历史公开版 **[v0.34.0-qiwolf.17](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.17)**，发行源码`0aced3ddbdcc`，Cargo0.34.0/schema40。包含Luna与DeepSeek推理关闭的可分发兼容、目录effort解析与原生thinking关闭控制，并保留移动端模型分类/筛选紧凑布局。兼容限定已核实的官方来源和精确型号；冲突拒绝，管理员手工列表及默认值保留，客户端显式参数优先，第三方不自动套用。[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40159567667)和[发布流程](https://github.com/qiwolf/tokengo/actions/runs/40159639375)成功；9个公开资产、匿名GHCR拉取、配套原生/容器生命周期及Key验收通过。build-test完整工作区Rust **1253通过、0失败、3忽略**，Python三组分别13、6、3项，重复覆盖不累加。见[版本说明](https://github.com/qiwolf/tokengo/blob/main/docs/releases/v0.34.0-qiwolf.17.md)与[发布记录](https://github.com/qiwolf/tokengo/blob/main/docs/acceptance/2026-10-25-qiwolf17-release/README.md)。标签及包内文档为构建快照，后补收据维护于main与Release页面，不移动已发布标签。

历史公开版 **[v0.34.0-qiwolf.16](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.16)**，发行源码`2702757fe472`，Cargo0.34.0/schema40。包含本地向量/重排轮询、OAuth结构化输出、输出上限与别名、截断终态、日志和重排计量修复。[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40122964321)和[发布流程](https://github.com/qiwolf/tokengo/actions/runs/40124162546)成功；9个公开资产、匿名GHCR拉取、配套原生/容器生命周期及Key验收通过。build-test完整工作区Rust **1239通过、0失败、3忽略**，Python三组分别13、6、3项，重复覆盖不累加。见[版本说明](https://github.com/qiwolf/tokengo/blob/main/docs/releases/v0.34.0-qiwolf.16.md)与[发布记录](https://github.com/qiwolf/tokengo/blob/main/docs/acceptance/2026-10-25-qiwolf16-release/README.md)。标签及包内文档为构建快照，后补收据维护于main与Release页面，不移动已发布标签。

历史公开版 **[v0.34.0-qiwolf.15](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.15)**，发行源码`c3ecd31250f0`，Cargo0.34.0/schema40。统一控制台、系统设置分组和关键弹窗，修正表单、聚焦与错误状态样式；没有业务接口或数据库迁移变更。本地合并后的原生/WASM构建及原生/容器测试通过；精确main CI和发行流程已成功，9个附件与GHCR镜像已公开。已验收UI完成284项有效浏览器检查。标签/包内文档为构建快照，后补收据维护于main和Release页面。见[版本说明](releases/v0.34.0-qiwolf.15.md)与[发布记录](acceptance/2026-10-25-qiwolf15-release/README.md)。

历史公开版 **[v0.34.0-qiwolf.14](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.14)**，发行源码`1386fa2d410e`，Cargo0.34.0/schema40。包含账务管理、模型映射移除与重加、共享候选与执行一致性修复；main CI及发布工作流成功，9个公开资产已发布。build-test完整Rust1182通过、0失败、3忽略，另Python22项；最终发行提交的native/WASM及原生/容器隔离运行已通过。公开9资产匿名校验、GHCR按digest实际匿名拉取、固定SHA Compose及原生/容器独立运行全部通过，见[版本说明](releases/v0.34.0-qiwolf.14.md)和[发行收据](acceptance/2026-10-24-qiwolf14-release/README.md)。237的真实推理与未定价账本验收属于此前私有修复构建，见[生产收据](maintenance/shared-deepseek-live-20261024/README.md)；本次公开发行没有再次升级237。标签/下载包文档为构建快照，后补收据维护于main和Release页面。

更新日期为 2026-11-18。本文区分代码实现、隔离验证和真实供应商验收，不提供机器专用部署信息。Cargo版本保留上游0.34.0；fork双版本分发标签、原生包和离线镜像以[GitHub Releases](https://github.com/qiwolf/tokengo/releases)实际附件为准，不从文档标题推定发布完成。

## 当前代码、部署与发布分界

### qiwolf.14 账务与模型管理发行

账务、模型映射生命周期和共享目标选择修复已正式发布，精确发行源码`1386fa2d410ece30e1a24009e21fa9a1979cdd01`。main CI及发行工作流成功，完整测试与最终SHA本地运行通过；公开9资产匿名下载、实际拉取、Compose及原生/容器运行独立验收全部通过。见[发行收据](acceptance/2026-10-24-qiwolf14-release/README.md)。237此前私有修复已完成真实DeepSeek共享调用和未定价用量账本验收，临时配置已清理，历史保留；[生产收据](maintenance/shared-deepseek-live-20261024/README.md)独立记录，本次公开发行未再次升级237。

### qiwolf.13 公开发行与后续生产升级

Chat→Responses effort对象兼容及6项回归已发布。精确main CI和发行CI成功，build-test完整1166通过/0失败/3忽略，另Python22；公开9资产、实际拉取与原生/容器运行通过。237冷备升级及既有Key真实Chat普通/流式/原生Responses验收、授权/Key和两条300×4096真实回退通过；手机/智能体应用内重试未代测。详见[发行收据](acceptance/2026-10-24-qiwolf13-release/README.md)及[独立升级收据](acceptance/2026-10-24-qiwolf13-upgrade237/README.md)。以下q12及更早记录保留各自时间与阶段，不作为当前版本。

### qiwolf.12公开发行与后续生产升级

发行源码 `6bf36fa917cd87209286c88a805ddc2cb6e52669`。[精确main CI](https://github.com/qiwolf/tokengo/actions/runs/40000977772)与[发布工作流](https://github.com/qiwolf/tokengo/actions/runs/40001310546)均成功。GitHub对精确发行提交运行完整Rust工作区，**1160通过、0失败、3忽略**。忽略项分别为由父测试调用的子进程helper、外部联网registry测试、需显式凭据的真实云到GPU向量/重排回退测试；不将三项统称为凭据缺失。本轮build-test重新执行**Web125项、Python22项**并通过，native/WASM release构建与本地原生/容器Key及生命周期检查通过。172个后端文件与此前0d0e6e7完整工作区检查的源码逐字节一致，后端沿用该证据；**没有在本轮build-test重新运行完整工作区**，也不将CI、旧检查和重复运行相加。

9个公开资产匿名下载校验通过。公开原生包 `tokengo-6bf36fa917cd-linux-x86_64.tar.gz` 的SHA256为 `aa4b94472ffecf6a5a941f2c05e5e7eb55ccd7b380da4409f2dfe06271eb3393`；GHCR不可变镜像为 `ghcr.io/qiwolf/tokengo@sha256:ac134402e1f4f3af17aa321b63a9e29235f41b597ef8f007dc822c2e6d93c583`。匿名实际拉取、离线镜像双标签、无.env固定引用Compose启动、非root/只读根、ready/WASM、重启/同卷重建、原生运行与原生/容器Key检查均通过。公开产物身份与本地独立构建hash分开，不混用。

公开发行隔离验收阶段没有访问或升级生产237；其后完成独立冷备升级，当时升级为qiwolf.12公开原生包。既有调用、共享入口授权、Key生命周期及300×4096真实上游回退通过，隔离副本清理完成，见[后续升级收据](acceptance/2026-10-24-qiwolf12-upgrade237/README.md)。此前私有 `0d0e6e7` 为升级前状态，不再表示当前运行版本。GPU分词器及8192窗口为独立现场配置，网关包不会自动修改。标签和资产内文档是构建时快照；最终发布后收据维护在main和Release页面，后补文档不表示资产重新打包。 具体忽略项、检查范围及产物身份见[最终收据](acceptance/2026-10-24-qiwolf12-release/README.md)。

### qiwolf.11公开发行与既有热修复

本版范围为 Chatbox 订阅 system 指令、Responses 显式会话、向量/重排真实负载与 v4 有界噪声兼容检查。300×4096 是完整验收样本，不限制用户请求；实际模型窗口和传输预算分别管理。单个来源续验失败不整体停用已核实健康的来源，真实容量拒绝可逐请求回退，原文和候选保留。详见[版本说明](releases/v0.34.0-qiwolf.11.md)与[能力合同](vector-model-capabilities.md)。

现场热修复已有真实长负载、云/GPU故障回退、共享入口授权、账务与清理证据；v4最终定向检查单次402通过。冻结中文集合的新新和新查询/旧索引组合未观察到主要召回指标退化；只对376条文本、46个审定查询成立。GPU官方分词器、8192窗口和外部Hermes稳定会话头是独立现场改动，不由网关包自动部署。完整客户端聊天UAT和调用方超时配置不在上述验收内。

**本版公开发行已独立验收。** 精确提交[CI](https://github.com/qiwolf/tokengo/actions/runs/39982597664)及[发布](https://github.com/qiwolf/tokengo/actions/runs/39984393819)成功；build-test完整Rust工作区1144通过、0失败、3忽略，另22项Python通过，native/WASM release构建成功。9个公开资产匿名下载校验、GHCR实际拉取、离线双标签、无.env固定引用Compose、非root/只读根、ready/WASM、重启与同卷重建、正式原生和容器Key检查通过。详见[最终收据](acceptance/2026-10-24-qiwolf11-release/README.md)。阶段性热修复与重复检查不叠加数量；3项忽略分别为由父测试调用的子进程辅助入口、外部注册表联网检查和需显式凭据的真实上游检查。

本次没有访问或升级生产，已部署热修复不表示现场已切换正式发行产物。标签及资产内文档为构建时快照，最终收据维护在main与Release页面，不追认先前资产已包含后补文档。


### qiwolf.9公开分发与独立验收

历史公开 **[v0.34.0-qiwolf.9](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.9)**，Cargo0.34.0/schema40。发行源码 `8598fc070ca4a91e700d5748947d0343766ad06b`；[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39898866368)与[打包发布](https://github.com/qiwolf/tokengo/actions/runs/39898890902)均通过。9个公开资产匿名下载校验、GHCR匿名按摘要拉取、原生与容器Key运行检查及无.env固定SHA Compose启动/重启/同卷重建通过。原生包SHA256 `8ef62e86b8f845add9d1404432980afb8776b7071ada89f39a740c11b26cea3a`；镜像 `ghcr.io/qiwolf/tokengo@sha256:a25ef92a226b8921e3339d744e718572f10fd7bf7e7b4258e1e8c77d7aa5250a`。最终发行源码在build-test完整工作区测试为 **1103通过、0失败、3忽略**，另 **22项Python通过**；精确提交GitHub CI独立成功，不把CI、214项历史定向检查或补丁重复运行相加为唯一测试总数。

原生及容器独立临时实例验证本人/管理员Key创建、精确显示、no-store、权限/CSRF/运维令牌隔离、撤销后不可调用及删除后不可读取。原生隔离库另核实AES密文、物理历史与无明文审计，以及hash-only历史409；容器检查不冒充生产库直查。未在本轮访问或升级237，现场Key交付及原生系统剪贴板仍引用各阶段既有证据，不从隔离Key API检查推定全部浏览器验收。标签及公开资产内的文档是发布前源码快照；完整发布后收据保存在main分支与GitHub Release说明中，不代表先前资产已包含后补回执。

完整结构化收据见[本次公开发行验收](acceptance/2026-10-23-qiwolf9-release/README.md)。历史214项定向检查及现场结果见[再次显示与系统剪贴板](acceptance/2026-10-23-key-reveal/README.md)，不与最终数量相加；历史Hermes无密文无法恢复的限制保留。

### qiwolf.8公开分发与独立验收（历史）

历史公开 **[v0.34.0-qiwolf.8](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.8)** 包含共享向量/重排回退、逐来源独立续验、回收站、透传服务授权与目录管理。Cargo0.34.0、schema40。发行源码 `ca008c7acfcc53d49c5c59670dd123fc28c37a5b`；[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39835960738)与[打包发布](https://github.com/qiwolf/tokengo/actions/runs/39837203892)通过。Linux x86_64 原生包与 linux/amd64 容器已公开，9个资产匿名下载校验、GHCR按摘要匿名拉取、无.env的Compose启动以及原生/容器实际运行和重启/同卷重建通过。镜像 `ghcr.io/qiwolf/tokengo@sha256:7f8517a515c80d25635d0093f28fe3159bc4bd39b1e946c8e147650a815fe3d4`；原生包SHA256 `e0bda84fe4a79fea2be5d9009151c043889a62d1996069af5970486363bbb616`。完整收据见[本版说明](releases/v0.34.0-qiwolf.8.md#发布收据)。标签及公开资产内的文档是发布前源码快照；完整发布后收据保存在main分支与GitHub Release说明中，不能据此声称资产携带本次最终回执。

最终发布源码 `ca008c7acfcc53d49c5c59670dd123fc28c37a5b` 在build-test以完整 `cargo test --workspace -- --test-threads=4` 验证，GitHub Ubuntu默认线程CI另行通过：两者各1095通过、0失败、3忽略，另22项Python通过；不是两者相加的独立测试总数。两组压力测试分别通过。build-test默认16线程完整运行曾出现本机连接和10秒尾部超时；保留原精确计数/状态断言，补充财务队列等待后形成此发布提交，不把隔离机高线程压力失败隐去或解释为所有生产环境的容量结论。

历史功能阶段（不与最终数字相加）：build-test首轮服务器932+Web122=1054通过、0失败、3忽略；追加用途分类定向服务器26+Web123=149通过、0失败。后者有重复覆盖，不合计为唯一测试总数，不宣称完整Cargo工作区或doc测试。已有Linux服务端与WASM发布构建通过；最终合并源码和公开交付产物已有上列独立验证。

现场有限验收包括共享向量1024维、重排有效结果、普通测试用户仅发现共享入口且底层直调403；自动续验逐来源处理，云端失效不整体停用健康且身份未变的备用来源。目录整理前后API调用名、来源/供应商ID、映射、实际类型、授权、价格、执行指纹和回退链保持一致。服务目录、用户/Key服务限制、撤权及临时配置清理有回执；界面验证筛选、音频/工具分类、详情草稿和取消。新用户保存复制另有普通HTTP/macOS系统剪贴板证据。数据库schema40、完整性/FK及结束时运行/未结/预占/outbox均通过核对。原有账号权限不因验收而收窄或扩大。

实际调用使用合成短文本，不证明全供应商、业务材料质量、长期GPU稳定性或全部客户端；展示用途不改变端点能力、auto类型或实际路由。三组源码与现场收据分别见[共享/续验](acceptance/2026-10-23-vector-shared/README.md)、[透传服务](acceptance/2026-10-23-services/README.md)和[目录整理](acceptance/2026-10-23-formal-catalog/README.md)。

### qiwolf.7公开分发（历史发布基线）

上一公开发行 **[v0.34.0-qiwolf.7](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.7)**，源码`684fa862c64bab5b16c438b7fb8db03295c5b8f4`。本次仅修复发布Compose中的固定GHCR SHA镜像引用、移除构建字段以及离线镜像匹配标签，不更改Rust业务逻辑或schema39。[精确提交CI](https://github.com/qiwolf/tokengo/actions/runs/39646529697)与[发布流程](https://github.com/qiwolf/tokengo/actions/runs/39646795983)均通过；本版9个公开资产匿名下载与SHA校验、native manifest提交匹配、离线双标签同config、GHCR匿名version/sha/latest同摘要检查均通过。本版配套Compose无build、无需.env、使用固定GHCR SHA引用；下载后真实启动、非root（UID10001）、只读根、ready和WASM通过。镜像完整smoke含重启/同卷重建，以及原生CLI/server/WASM、root透传CRUD/密钥掩码/内部渠道隐藏、ops90项清单与签发/身份/禁止新透传管理403/撤销401均通过。运行环境为Linux x86_64隔离构建测试机，本次无macOS或跨架构仿真，不从qiwolf.6借用运行结论。固定镜像摘要为 `ghcr.io/qiwolf/tokengo@sha256:92f3b51bf235098d1d68ab76319bd3c0832c7bebb092ceae97d25312339b931a`。详见[本版说明](releases/v0.34.0-qiwolf.7.md)。

### 2026-10-22正式路由与调用方切换（当日历史状态）

截至2026-10-22该次验收，现场实例运行qiwolf.6源码 `d5660992a6a1ef0b320ff143a19404ac3abad23e`、schema39；本轮未升级qiwolf.7二进制。Face、CLIP/OCR和MinerU三条正式路由启用并保留，各自独立VKey只授权本路由与计费接入，禁止LLM模型调用。网关单价0且按次记账，实际GPU成本未知。Face、CLIP文本/图像、OCR标记合成请求均HTTP200，直连/代理正文对等且新账完成。最终数据库integrity检查正常、外键错误0、全实例未结算与预占均0；正式路由与专用Key保持有效。

MT Photos人脸与共享智能识别两项配置已切至网关；其他模型、线程及阈值保留，仅应用配置重载，PostgreSQL/Redis未重启。AI容器原有GPU访问丢失，本轮只重启该容器一次恢复CUDA，随后OCR直连/代理验收通过。没有触发图库重扫，也没有自然后台任务完成的证据；不能把合成调用解释为全部后台流程或长期GPU稳定性验收。

本机doc-extract默认入口已改专用网关与安全凭据文件，健康和上传均鉴权，上传等待1050秒。10项回归、Mac合成PNG真实CLI返回mineru-gpu与标记、两笔完成账通过。该项为本机外部客户端的运维改动，不代表其他机器/MCP/所有外部消费者迁移；MinerU原生异步资源链仍不支持。

### qiwolf.6发布与2026-10-21临时验收（历史证据）

历史正式分发 **[v0.34.0-qiwolf.6 · 通用 HTTP 透传与 MinerU 同步接入](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.6)** 包含[通用 HTTP 透传](passthrough.md)、schema39、独立路由授权/静态凭据/按次账本及手动诊断，并提供可选MinerU同步客户端。完整实现合同见[开发文档](passthrough-development.md)。

已公开发布，源码为 `d5660992a6a1ef0b320ff143a19404ac3abad23e`。[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39557401353)通过：Rust 998通过、0失败、2忽略，另有13项Python客户端测试及WASM检查通过；[Linux AMD64 打包与发布](https://github.com/qiwolf/tokengo/actions/runs/39557540103)通过。9个公开附件重新下载校验通过，原生包匿名下载与GHCR匿名拉取通过，当日版本、提交与latest标签对应同一摘要（latest随后可变）：`ghcr.io/qiwolf/tokengo@sha256:13b327a4d0c308fbdb7734d4e0550f58589aac1bafed57775cb06cd74f64034f`。

下载后原生CLI/服务端/WASM实际运行，以及透传管理、凭据脱敏、内部渠道隔离与运维令牌权限回归通过；发布容器的非root、只读根、就绪、主密钥权限、重启及同卷重建检查通过。本机运行复核采用macOS Docker Linux AMD64仿真，不证明ARM64原生支持或裸机性能。

部署实例已完成schema38→39迁移与业务验证：Face合成图、CLIP合成文本通过网关均返回200，与直连响应正文逐字节一致；MinerU合成PDF同步解析完成，返回验收标记。6条按次业务账单各50 microUSD，3次root手动诊断记系统诊断账，不扣用户预算，结束时预占为0。该日临时测试配置与凭据已清理，当时未保留永久路由或切换调用方；不适用于上述22日正式接入的新状态。以上是合成业务验证，不代表真人识别精度、真实文档质量、长期GPU稳定性或全部客户端验收；MinerU原生异步接口仍未支持。

以下为上一正式分发的独立历史证据，不作为本次新增功能的验证：

正式分发 **[v0.34.0-qiwolf.5 · 智能体运维令牌](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.5)** 的源码为 `b31cb4173ff6c4f169045ffc4c57630f43981362`。[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39525728580)通过（970通过、0失败、2忽略）；[Linux AMD64 打包与发布流程](https://github.com/qiwolf/tokengo/actions/runs/39525744869)通过。9个公开附件已重新下载并校验；原生包实际运行、令牌签发/身份/90项能力/撤销后401，以及GHCR按摘要匿名拉取、隔离容器初始化/重启/同卷重建均通过。下载后本机运行使用 Linux AMD64 仿真，不宣称 ARM64 原生发行或性能验收。

本版新增独立[运维令牌](operations-tokens.md)：单档站点运维权限、默认90天、最多20把有效令牌、独立撤销与审计、明确的方法/路径白名单和诊断脱敏。运维令牌不能代替推理Key、读取现有凭据明文、管理root身份或继续签发令牌。迁移新增schema38；root正常修改登录名/密码撤销其浏览器会话，但不撤销独立运维令牌，安全重置才同时撤销管理会话和全部运维令牌。专项回归覆盖撤销竞态、审计失败回滚与上游回显敏感信息。

测试实例已在公开发布前部署同一业务/Cargo/前端源码并验收schema38；公开发布另外更新了文档和离线文档打包内容，没有再部署该实例。源码匹配不代表运行二进制与公开附件具有相同摘要。上述发布验收使用隔离数据和受控来源，不新增真实供应商付费调用的验收结论。

## 历史版本与阶段验收

以下保留各阶段的精确提交、测试数量和范围，不能作为当前版本的新验收结果。

历史正式分发 **[v0.34.0-qiwolf.4](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.4)** 的源码为 `15c11c00fa31d3a498a5f86e16d23e20f2bb6503`。[Rust/WASM CI](https://github.com/qiwolf/tokengo/actions/runs/39469007908)通过（944通过、0失败、2忽略）；[Linux AMD64 双分发流程](https://github.com/qiwolf/tokengo/actions/runs/39469063851)通过，原生与离线镜像下载校验、GHCR按摘要匿名拉取和隔离容器初始化/重启/同卷重建均通过。本机再次运行采用 Docker Desktop 的 Linux AMD64 仿真，不宣称 ARM64 原生发行或性能验收。功能代码 `febb2c91ff51516716a4a40c502d7b41316796f9` 已部署至测试实例，前后端同提交，schema37、53表及历史保护核对通过；本轮发布没有更换该测试实例的程序。

本轮前端105项、服务端库及两类集成共305项通过后，追加来源归属迁移、OAuth MIME/gzip/SSE与工具类型的必要定向回归通过。真实 OAuth Responses 最终输入15/输出5 Token，订阅USD成本未知；独立 Search/Fetch 各1次且各记录750 microUSD。三类均系统诊断、不扣用户额度。首次 OAuth 响应解析失败保留账本，修复后独立重验成功，不覆盖失败证据；本轮未重跑960次外部压力。

浏览器检查覆盖可见授权候选、既有兼容授权保留/撤销取消、管理员与普通用户保存、探针字段保存/取消/启停、桌面与390px布局。三类临时探针通过API逐项删除读回；本轮未逐类型重复GUI删除确认。原供应方、模型、价格、普通用户额度与历史保持；临时用户正常归档，测试Key撤销。探针完整合同见[自定义探针](custom-probes.md)。

此前正式分发为 [v0.34.0-qiwolf.3](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.3)，运行代码/原生包/容器均来自 `f2943d9707e16b231af7e291d4688f3e307ccc4f`。GitHub Rust/WASM CI通过（869通过/0失败/2忽略），同提交AMD64原生包与容器CI、本机镜像导入和隔离生命周期检查通过。目标已冷备升级，schema37及全部53表、SQL对象、序列、环境与主密钥保持。现网既有本地供应方已独立整理为一个渠道、5地址、5凭据、6模型映射，原ID、权限、价格和历史保留；安装包不会按IP自动合并其他部署。上线后已使用原有个人Key真实调用自有Chat、Embeddings、Rerank，均200、原来源结算，运行中/未结/预占均0。Rerank未返回usage，账本保持未知；unpriced不等于免费。线上已有Key可见、留空保留密钥、指定Key目录探测和模型输入顺序已检查，390px布局已验证。

前一正式分发 [v0.34.0-qiwolf.2](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.2) 来自 `3d5c448c408664a14ac0c4400c3dd70f63f2694b`（859通过/0失败/2忽略），完成schema36→37及用户/渠道七项界面修复，其历史证据不代替本版新目录接口验收。

上一版另有14项渠道回归及受控loopback Chat/Embeddings/Rerank三个独立端口实际网关验收，精确路径、映射、凭据隔离与三条账本守恒通过；不把它称为真实供应商推理验收。两个旧测试修复HTTP结束即读异步诊断记录的断言竞态，保持严格最终计数与状态，产品记账逻辑未变。以下为历史阶段，不能代替当前精确版本。

前一正式分发[v0.34.0-qiwolf.1](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.1)来自`ad4aea11f93edc8c46d66979d5cc550801b5848a`（852通过/0失败/2忽略），已单独完成schema34→36及960次自有模型新池记账验收；该历史结果不代替本版新功能验证。

- 已实测目标服务升级到 `87e49b58ae6143503d884d0118d9a6885fb1496b`：原生包/配套WASM更新，业务表及schema保护核对保持，MiniCPM一次真实调用输入20/输出1 Token成功。此结果属于87e，不证明随后统一用户页面或容器新版本已上线。
- 后续容器与优雅退出基线 `74c8800aeb7166275575fb0dfa9019c55bc0045a` 已推送；本机Linux ARM64源码镜像完成服务端/CLI/WASM构建及非root、鉴权、实际WASM、主密钥0600、重启持久化和两次正常停止检查。此结果不替代最终AMD64分发镜像CI。
- 第一阶段统一用户、Browser自助Key与点选策略的精确提交 `48960927cceaf67ecc45f8ed57bda38ac8ff5599` 完成Rust/WASM CI、同提交AMD64原生包/容器构建与容器生命周期检查，已部署。冷备前后全部业务表/schema一致，已有浏览器会话可正常打开统一用户页。隔离浏览器已验证普通用户自助创建、使用与撤销Key及390px布局；实际推理使用本机受控来源。
- 新的渠道多Key池和用户私有路由已有23项渠道/池、10项私有路由、20项网关HTTP定向回归通过。真实冷备离线演练schema34→36、36来源不变，旧6分组整理为19入口/20凭据，所有受保护旧表与schema保持，二次backfill幂等；另有10个保护反例被拒绝。本轮全仓852通过、0失败、2忽略；隔离浏览器验证渠道/Key增改停用、虚拟名顺序与每周时段、真实别名调用和账单，以及390px无横向溢出、无JSON编辑。新池路径自有模型960次真实请求全部成功且960账本结算守恒（使用独立本地测试价1 microUSD/Token，不是供应商实付账单）（客户端最高128并发、来源及凭据保护并发4，非128路GPU生成）。同一运行提交的双分发CI、正式Release及目标原生升级现已核验；详见本页顶部与Release随附验收记录。

第一阶段实际没有新增schema、用户整体到期/自助开关，固定32把活动Key；沿用microUSD金额上限，未实现原始Token套餐、月周期或用户/Key policy版本409；自定义探针现已独立实现并带自身配置版本保护。完整覆盖见[需求状态](requirements-status.md)，实际API见[账号与自助Key合同](account-login.md)。旧用户与面板账号兼容API不再是主UI的手工关联路径；root保留独立安全身份。

## 本轮服务商与模型管理

服务商分组、原连接独立保留、模型启停、公开模型清单与兼容别名隐藏已实现。推理档位读取真实目录声明，来源不明时保留未知或由管理员明确确认；客户端原生参数优先。隔离浏览器已验证新增模型即时更新父表、模型停用与恢复、默认档位保存与恢复服务商默认，以及手机 390px 布局。

服务商分组与原生档位功能已部署，并在真实控制台完成一次官方目录读取：`gpt-6.1-sol` 声明 low / medium / high / xhigh / max / ultra，仍使用服务商默认。现有个人 VKey 的模型清单已显示三个标准 GPT 名称、收起十个旧档位别名；未扩大其权限。此处证明目录声明和管理链路，不证明每个档位均已进行推理实测。

发布核对保留了原连接、账号会话、权限、价格、OAuth 绑定、历史账本及环境主密钥；启动期间旧视觉退避记录保持。已修复管理字段改变旧视觉探测指纹的问题并新增兼容回归。初次被拦截的升级曾可能唤醒既有视觉任务，其请求是否完成或收费尚不确定；不能将部署脚本未发推理扩大为全部后台活动均无调用。

历史服务商与原生档位生产基线为 `d8635543cdb7fdbc0cb16a731947bb40b226fc53`，随后 `57382c8` 更新卡片样式；本次已实测升级到上述87e，包含并发写入修复与协议矩阵。统一用户已按4896092单独部署；多Key与私有策略的后续上线不能用上述历史升级结果代替。最终分支 CI、界面资产和审阅状态见 [PR #3](https://github.com/qiwolf/tokengo/pull/3) 与 [GitHub Actions](https://github.com/qiwolf/tokengo/actions)。CI 结论须按提交匹配，不用历史测试数量替代当前结果。

## 已有有限真实验证

| 范围 | 已有证据 | 仍未证明 |
| --- | --- | --- |
| 多用户 / 多 VKey / 账务 | 权限、父级预算、范围隔离、持久预占结算及恢复回归；部署保全核对 | 多实例共享配额、供应商最终账单完全一致 |
| 模型来源 | 原非 GPT 来源中 11 个完成有限用途调用；5 个余额或额度不足由用户明确暂缓 | 所有来源目前可用、任意模型的完整能力 |
| 原生与协议转换 | Chat / Responses / Messages 的可表示文本和客户端函数工具；指定客户端单工具循环与流式修复验证 | 全部客户端插件；签名、加密和任意不透明状态的无损跨协议转换 |
| 独立 OpenAI OAuth | 官方登录授权、目录、有限文本、指定 Codex 工具闭环及 GPT 到 Chat 流式样例 | 任意订阅转换、实际 priority 加速、真实加密推理重放、未到期 token 的强制轮转 |
| DeepSeek Search / Fetch | 各一次真实请求及独立按次入账 | 自动接管客户端内置搜索、供应商最终账单对账 |
| 向量、重排、图像与语音 | 有限原生用途样例 | 完整召回基准、独立音视频或文件 API 的全面转换 |
| 看板 | 真实请求指标、分组与明细、预算价格和逐尝试账本 | 完整成本趋势图或通用 BI 系统 |

真实供应商结果属于其测试提交和当时账号状态，不能用作持续可用性保证。自动识别档位读取目录，不证明供应商每个档位已进行付费推理实测。新模型名称与可选档位以当前授权来源返回的目录为准。

## 运行与安全边界

主流程使用统一用户、账号密码和同源HttpOnly会话；内部凭证与权益分表保留，VKey不等于root管理员。管理员变更登录名或密码须验证当前密码并撤销其浏览器会话；独立运维令牌继续有效，须单独撤销或执行安全重置。现有内网部署不能替代公网 HTTPS 验收；新部署应遵循 [部署指南](deployment.md) 先初始化、固定审阅提交、保留数据库与主密钥的一致备份，再开放访问。

现有 LiteLLM 未被替换或切流。固定 DNS、离机灾备、所有移动端和浏览器的全面验收，以及更多供应商专用订阅适配仍有后续工作。
