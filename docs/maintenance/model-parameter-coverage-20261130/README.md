# 全渠道模型参数覆盖专项记录（2026-11-30）

状态：本轮实现、build-test验证与部署待完成。以下记录已取得的目录与文档证据，以及待验收行为；不表示新增代码已通过验收。此前[千问联动](../qwen-context-output-20261130/README.md)、[用户参数入口](../user-model-parameters-20261130/README.md)和[首屏修正](../user-model-parameters-visibility-20261130/README.md)的历史结论保持独立。

## 问题与范围

现场基线为29个启用渠道、32个路由模型、96条规格。千问参数已有专项规则，其余来源多数输入、输出或推理字段未知。当前通用展示还把嵌入、重排、ASR、搜索与抓取等任务套入Chat字段，需要区分“适用但未声明”和“不适用”。

本轮拟按真实任务与协议泛化API参数元数据；补齐目录的嵌套`limit.context/input/output`等结构；保留精确型号、声明来源与读取时点。不同来源、账号或认证执行器的容量不能按相似名称合并。人工配置、授权候选、账户绑定、价格和凭据设置须保留；价格参考值、输出使用参考和默认值不能充当参数硬上限。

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

## 待验收

在build-test同步最新源码后，验证嵌套目录解析、来源优先级、原生字段计数、任务适用性及已授权模型聚合；验证未知与不适用可区分，匿名目录差异不覆盖账户权限，输出参考不变成执行cap。普通用户API与管理员/用户页面须显示相同来源语义，并覆盖桌面、手机、长参数和已知/未知/不适用组合。

完成必要构建与回归后，另记录实际部署、生产只读读回、配置摘要和页面证据。未完成前不标注通过、不追加推理实测结论、不更改既有正式版本历史。状态汇总见[发布记录](../../releases/main-2026-11-30-model-parameter-coverage.md)。
