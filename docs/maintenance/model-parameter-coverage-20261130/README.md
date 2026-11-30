# 全渠道模型参数覆盖专项记录（2026-11-30）

状态：本轮参数元数据实现、build-test构建与必要回归、公开入口页面/API验收及部署已完成。以下保留目录与文档证据及容量边界。此前[千问联动](../qwen-context-output-20261130/README.md)、[用户参数入口](../user-model-parameters-20261130/README.md)和[首屏修正](../user-model-parameters-visibility-20261130/README.md)的历史结论保持独立。

## 问题与范围

现场基线为29个启用渠道、32个路由模型、96条规格。千问参数已有专项规则，其余来源多数输入、输出或推理字段未知。当前通用展示还把嵌入、重排、ASR、搜索与抓取等任务套入Chat字段，需要区分“适用但未声明”和“不适用”。

本轮拟按真实任务与协议泛化API参数元数据；补齐通用目录的嵌套`limit.context`、`limits.context`和`meta.n_ctx`上下文结构；保留精确型号、声明来源与读取时点。不同来源、账号或认证执行器的容量不能按相似名称合并。人工配置、授权候选、账户绑定、价格和凭据设置须保留；价格参考值、输出使用参考和默认值不能充当参数硬上限。

## 已取得证据及边界

| 来源 | 本轮证据 | 可采用的边界 |
| --- | --- | --- |
| DeepSeek原厂`deepseek-flash` | 官方当前型号DeepSeek-V4.1-Flash-1017；上下文1048576，Chat `max_tokens`上限393216，包含推理与可见输出 | 未单列固定最大输入；655360是按最大输出推算的剩余预留，不是官方输入上限；服务端工具场景按每个推理步骤计上限 |
| OpenAI原厂五个精确GPT型号 | 标准API官方模型页明确上下文1050000、最大输入922000、最大输出128000；Chat `max_completion_tokens`和Responses `max_output_tokens`计入推理 | 仅适用于已确认的原厂标准API路径；不得直接套给OAuth/Codex或中转账号。旧`max_tokens`不能泛化为全部新型号的受支持字段 |
| OAuth来源27/28/31 | 共用账户目录实际返回五型号；默认上下文为272000或500000，`max_context_window`为872000，含默认及支持推理档位 | 五型号均未返回最大输入和最大输出；默认窗口、最大窗口与人工绑定值分别保留，不能套原厂API的128000输出 |
| OpenCode Go来源60 | 官方匿名目录精确型号`deepseek-v4.1-flash`，`limit.context=1000000`、`limit.output=384000`；现场discover读取到相同声明 | 没有独立输入上限；不能把context再标成input cap。通用catalog尚漏读嵌套context；384000不能替换成原厂393216，字段计数合同仍需保留未知 |
| CommandGo来源58/59 | 官方匿名目录及现场目录context为1000000 | 未声明输出上限与推理档位；现有配置1048576/393216不是目录证明的能力 |
| 中转来源64/66 | 现场目录型号匹配；未返回输入、输出、上下文或推理档位 | 既有922000/128000为配置值；逻辑名称或原厂文档不能升级为该来源账号容量 |
| 本地来源1 | 精确目录ID匹配；目录与`/props`运行上下文131072，训练声明262144 | 运行与训练声明分开；`n_predict=-1`不表示正数输出上限或无限输出 |
| 本地来源4/5 | 运行上下文均65536；目录ID为模型文件路径，与配置upstream不同 | 需显式记录配置名、目录ID与props型号的关联，不按相似名称自动合并 |
| 本地嵌入9/54、重排3/55 | 嵌入目录上下文8192、原始`n_embd=1024`；重排三个已检查标准端点均404 | 未确认原生Ollama身份或嵌入实例运行窗口；重排404不证明不支持重排，训练宽度也不自动等于调用输出维度 |

五个OpenAI型号为`gpt-6-luna`、`gpt-6.1-sol`、`gpt-6.1-terra`、`gpt-6.2-astra`、`gpt-6.2-sol`。模式支持、请求字段与计数规则按精确型号和真实执行器保留；不补造按模式变化的输出上限。

官方主来源包括[DeepSeek模型目录](https://api-docs.deepseek.com/api/list-models/)、[Chat参数](https://api-docs.deepseek.com/api/create-chat-completion/)、[OpenAI模型文档](https://developers.openai.com/api/docs/models/gpt-6.2-sol)、[OpenCode Models API](https://opencode.ai/docs/console/api/models/)、[Go匿名目录](https://opencode.ai/zen/go/v1/models)、[CommandGo提供方说明](https://commandcode.ai/docs/provider)及[匿名目录](https://api.commandcode.ai/provider/v1/models)。逐型号URL、HTTP状态与文件摘要保存在本轮官方证据中；匿名目录不证明当前密钥或工作区可用权限。

## 现场核查范围

build-test经正式API完成19次limits/discover、6次源models刷新及1次账户OAuth目录读取，均HTTP200；未发推理请求。四组执行配置摘要前后一致；目录与声明缓存按授权更新，不把缓存更新说成完全无写入。

本地服务只读检查了`GET /v1/models`、`GET /props`、`GET /api/version`。未确认原生Ollama后未调用`POST /api/show`；没有模型加载、下载、升级或配置修改。本轮没有长上下文、最大输出、嵌入、重排或ASR真实容量验收。

本机证据根目录：`/Users/andy/Documents/ChatGPT/LLM 中转站开发/review/model-parameter-coverage-20261130/`。

- 基线：`evidence/01-inventory.json`、`evidence/01-summary.txt`。
- 官方：`官方参数核实-DeepSeek-OpenAI-OpenCode-CommandGo.md`、`evidence/official/research-fetch-receipt.json`、`evidence/official/confirmed-facts.json`及21份公开原文。
- 线上目录：`evidence/catalog/目录核查结论.md`、`result.json`、`reasoning-result.json`、`configuration-unchanged.json`及`manifest.json`。
- 本地运行时：`evidence/runtime/README.md`、`01-anonymous-metadata.json`、`02-configured-identifiers.json`及`SHA256SUMS`。

证据仅保留白名单元数据与摘要，不保存凭据、完整OAuth响应或内部服务地址。

## 已完成验收与范围

已部署运行补丁`a30f852a81f2`，schema51；build-test同步源码后完成构建与必要回归，日志和Linux/WASM制品已取回Mac。普通用户21模型的API/页面元数据一致；桌面1440与手机宽度390的20项参数场景通过，后续人工/声明上下文差异另6项通过；29项公网资源摘要与制品一致。渠道、映射、推理配置及凭据等11组配置摘要和andy账号授权保留，临时用户68—71及Key159—162已停用且无推理。

基线回归为后端709通过/5忽略、Web239通过。最终增量源码额外通过6项通用参数、6项API、11项格式回归；不将重叠数量相加冒充独立覆盖。独立审阅发现的2项展示语义缺口已修复，另补人工设置/来源上下文并列及差异提示。`context_limits.manual/source_declared`与匿名来源投影对客户端可读；保留人工覆盖优先级，不以其证明账户容量。

编译期间一组旧快照构建因审查修订主动终止，日志标记superseded；线上验收脚本的字段shape、Playwright参数及分类筛选错误亦保留，修正后实际20项和补充6项均通过。未运行极限容量或模型推理。Chromium桌面/手机宽度验收不等同真机Safari。

生产路径：`/opt/tokengo/releases/model-parameters-a30f852a81f2-72cd3c1b`；冷备：`/var/backups/tokengo/model-parameters-20261130T155910Z`（0700/0600）。回滚切回`/opt/tokengo/releases/model-parameters-8219267ceca4-24b187d5`后重启tokengo，保留现行业务数据库；首次本轮补丁及其更早回滚链分别留证。最终源码`a30f852a81f2`；11组配置哈希、二进制、schema及andy授权复核见本机`evidence/final-verification.json`。正式标签和公开附件未移动，未推送GitHub。
