# 服务商渠道与连接

在“供应商与接入”统一管理上游渠道、凭据及模型。首次接入从“新建渠道”开始；已有渠道用“管理上游Key”和“管理模型”维护。在线渠道以唯一API URL和多Key池为主操作入口，详见[渠道Key池与用户私有调用策略](provider-key-pools.md)。原连接ID保全继续适用，删除合同见文末；旧版“分组不共享凭据并发”仅指池引入之前。

## 从“新建渠道”开始

渠道首页的“新建渠道”直接进入三步接入流程，无需先完成旧版服务商名称与地址表单：

1. **家族与认证**：从带Logo的模型家族卡片选择，默认显示两行，点击居中的“更多模型”展开其余家族；选择API或订阅OAuth线路，填写渠道名称与对应凭据。API地址可按实际服务修改，本地服务保持API Key或免密模式。
2. **选择模型**：保存凭据后读取该来源目录并保存模型映射。Kimi/Copilot使用账号目录；MiniMax是明确标记的官方公共型号目录，不等于该账号订阅权益。首次绑定仍需核实输入、输出Token边界。
3. **参数与转发**：检查刚保存来源的协议、参数与代理。客户端接入协议是用户调用TokenGo的协议，供应方接口协议是TokenGo调用上游的协议；可用性受来源原生声明及转换开关约束。

新建渠道还提供带品牌图标的常用服务商预设，点击后选择API认证并填入地址和默认渠道名称；自填渠道名称会保留，地址仍可修改。以下地址于2026-11-02核对：

| 选项 | 默认API URL |
| --- | --- |
| OpenCode Go | `https://opencode.ai/inference/go/openai/v1` |
| OpenCode 按量 | `https://opencode.ai/inference/openai/v1` |
| CommandGo | `https://api.commandcode.ai/provider/v1` |
| OpenDesign | `https://amr-link.open-design.ai/v1` |

服务商预设默认归入“其他 / 多家族”，不会凭品牌推断模型权限、协议或参数能力。随后改选模型家族会退出服务商预设；已手工填写的地址仍保留。CommandGo对应Command Code服务，应使用具有API权限的套餐账号。

OpenCode新版推理入口和模型目录分开：TokenGo仅对官方HTTPS标准端口的已知协议前缀使用同源共享目录，不改推理地址、不影响第三方代理。新建OpenCode Go API凭据会加上独立客户端标识及稳定会话头模板；已有凭据不会自动重写。Responses客户端应提供稳定的 `x-session-id` 或 `x-opencode-session`，不能把每次变化的UUID或 `prompt_cache_key` 当成对话身份。

官方依据：[OpenCode入口与会话](https://opencode.ai/v2/docs/console/harnesses)、[Command Code Provider API](https://commandcode.ai/docs/provider)、[OpenDesign Cloud API设置](https://open-design.ai/zh/help/cloud-api/#api-keys)。OpenDesign完整地址由官方页面的连接设置截图核对；预设不代表账号额度或真实调用已通过验收。

ChatGPT/Codex沿用既有PKCE流程；Kimi、MiniMax中国/Global与Copilot默认内置有出处的公开客户端标识，不要求新使用者先配置独立Client ID占位。OAuth仍须用户在官方页面完成自己的账号确认，不能用API Key冒充；Copilot授权页显示注册应用OpenCode，目前只接账号目录明确支持Chat的模型。真实账号权限和调用结果仍需逐账号验证，详见[OAuth来源与边界](oauth-providers.md)。

首次保存凭据前关闭或取消，不会新增空渠道。首次保存后渠道及凭据已持久化，关闭流程保留配置，可从“管理上游Key”继续。保存响应丢失或读回结果不确定时，界面会阻止重复提交；关闭并刷新列表确认结果，不要重复新建，也不会自动级联删除可能已保存的凭据。

模型家族只用于组织接入，不自动授予上游能力或缩减目录。参数规则见[模型家族与参数合同](references/provider-parameter-contracts.md)，家族、渠道和具体接入的出口优先级见[网络与代理](outbound-proxy.md)。

![新建渠道中的模型家族选择](images/new-channel-families.png)

上图为q18隔离实例的真实界面；家族用于整理接入，不承诺每个家族的所有认证与型号均可用。

## 渠道、接入与兼容接口

服务商渠道是显式配置的父层；下面的连接仍保留原channel ID。相同域名、模型名或供应商品牌不自动合并凭据，父层不宣称共享并发、价格或账号配额。OAuth绑定、VKey allowed_channels和fallback目标继续引用原连接ID；会话不再固定来源。

迁移33新增provider_channels、provider_connections；每连接最多一个父层。未分组连接仍可见且照旧路由。channel_models.enabled默认true；停用不删除upstream/vision/drop_fields，重新启用恢复原配置。来源有效条件为父层启用（无父层则true）、连接启用、mapping启用、逻辑模型全局启用及原权限/能力/路由限制全部满足。

本页业务管理接口支持root会话及明确登记的独立运维令牌，具体方法与路径以 `/api/ops/capabilities` 为准，接入方式见[运维令牌](operations-tokens.md)。Cookie写入继承X-Tokengo-Panel:1及同源校验；旧无Cookie root运维Bearer保留兼容，API admin VKey不能管理这些接口。历史上游Key明文查看仍限root；独立运维令牌不能读取历史密钥或绑定OAuth账号，响应另执行机器脱敏投影。错误沿用error.message/type；无凭据值出现在新增DTO。

| 接口 | 请求 | 返回 |
| --- | --- | --- |
| GET /api/providers | 无 | `{providers:[Provider],ungrouped_connection_ids:[id]}` |
| POST /api/providers | `{name,enabled?:true}` | `{provider:Provider}` |
| PUT /api/providers/{id} | `{name,enabled}` | `{provider:Provider}` |
| DELETE /api/providers/{id} | 无 | 确认删除所属可变配置；存在运行请求或未结算项时拒绝 |
| PUT /api/channels/{id}/provider | `{provider_id:id或null}` | `{ok:true}` |
| PUT /api/providers/{id}/models/enabled | `{model,enabled,connection_ids:[id]}` | `{ok:true,updated_connection_ids:[id]}` |
| PUT /api/channels/{id}/models/enabled | `{model,enabled}` | `{ok:true}` |
| PUT /api/model-visibility?model=URL编码名字 | `{visible}` | `{ok:true,model,visible}` |
| PUT /api/channels/{id}/models/reasoning | `{model,manual_levels:null或[string],default_effort:null或string}` | `{reasoning:ReasoningCapabilities}` |

Provider为`{id,name,enabled,connection_ids,models:[{name,visible,global_enabled,declared_connection_ids,enabled_connection_ids,routable_connection_ids}]}`。enabled_connection_ids只描述mapping本身开关；routable_connection_ids同时考虑父层/连接/全局模型/路由限制，不承诺下一次请求供应商一定成功。批量开关要求显式1..256个不同正ID，全部连接必须仍属于该父层且声明该logical；一次验证后事务写入，任一错误不部分修改。无父层批量默认scope、无隐式全量扩张。

旧GET /api/channels新增provider_id/provider_name/provider_enabled，model项新增enabled与reasoning。旧连接save的model项可传enabled；未传时同名既有mapping保留状态，新mapping默认启用。显式删mapping仍是高级删除操作，不等价普通停用。

GET /api/model-routes保留所有原字段，新增visible及sources：`{connection_id,connection_name,provider_id,provider_name,provider_enabled,connection_enabled,model_enabled,reasoning}`。declared_by保留所有声明映射，routed是最终全局可用事实；UI可以展示停用项以恢复。兼容旧alias可显式设visible=false，从/v1/models和auto排除，但直接请求继续可用；名称本身不被用于推断档位或隐藏规则。

ReasoningCapabilities包含`status`、`levels`、`source`、`reason`、`default_effort`、`configured_default`、`manual_levels`，并以`upstream_levels`、`documented_levels`、`verified_levels`、`compatibility_levels`区分依据。按每个连接+logical读取，不把多个来源档位求并集冒充所有来源都支持。档位可来自有效目录声明、精确官方来源/型号合同的文档补充或明确人工设置；文档补充不伪装成目录声明或当前账号实测。过期、冲突和明确不支持的目录不被兜底覆盖；单独boolean reasoning不推断low/high。默认仅在客户端未传原生参数时补充，配置null表示沿供应商默认；Chat reasoning_effort与Responses reasoning.effort由受测转换器处理。不通过模型名后缀选择推理档位，无法表示的协议语义仍拒绝。旧OAuth连接级low/medium/high绑定枚举保留兼容；新档位默认通过mapping配置，不重建OAuth账号或表。

千问官方`maas.qianwenaiapi.com/compatible-mode/v1`与`token-plan.maas.qianwenaiapi.com/compatible-mode/v1`已纳入精确自动识别；已有及新建来源共用已收录型号规则，显式参数档案覆盖仍保留。不凭相似域名、家族或未来型号名推断能力。普通用户、Key及管理员参数展示与来源差异见[模型参数与客户端配置](model-parameters.md)。


本轮不迁移或重写历史账本/价格/密钥/连接ID、不做真实供应商推理验收。新增能力的实际回归与部署状态另见交付证据。


## 渠道界面与删除边界

渠道首页以供应方为主体，模型管理、渠道编辑、上游 Key 管理及“诊断与分组”按任务打开。Key 编辑与模型选择为独立操作；模型卡片和操作行紧凑显示，状态与启停按钮分开。原生推理、协议字段及模型路由通过页面控件配置，不要求手写 JSON。

删除需明确确认，后端在同一个事务中执行以下规则：

- 删除渠道会清理其 Key、接入模型映射、来源白名单、失去全部来源的显式模型授权及相关路由引用；仍由其他来源声明的模型不会因此失去全部授权。最后一项显式授权移除后保留空集合，不能变成允许全部。
- 私有虚拟路由移除相应目标并重排顺序与时段引用；没有目标或出现空时段的策略停用，避免静默改走默认链。
- 删除独立接入时，如同一凭据仍有其他模型部署，保留其有效密钥承载；归属异常或损坏配置导致无法安全处理时整体回滚。
- 已有请求、尝试、财务账本及版本化价格历史保留，审计记录保存删除动作及来源身份；不会删除历史来绕过依赖。
- 存在进行中的请求、未结算账本或活跃恢复探测租约时拒绝删除，应待其完成后重试。停用适用于暂时不使用而希望保留完整配置的渠道。

用户删除另采用归档：撤销 Key、移除登录与私有路由，保留用户稳定身份及账务记录。以上是已实现的生命周期规则，不代表所有历史阶段都采用相同删除策略；发布与部署状态见[验收状态](acceptance-status.md)。

## 本地向量节点等权轮询

模型路由可配置 `local_strategy: "round_robin"`，在本地Embeddings/Rerank获授权来源间按请求轮转起点，并沿用故障切换；`ordered`或省略继承已有Key策略。在线Key按当前priority/concurrent策略和实时负载选择，不再读取历史用户粘性；OAuth/native请求同样按当前规则选源。游标按调用入口、owner、provider及目标模型隔离，进程重启后重置；不是分布式加权或等GPU利用率承诺。来源身份变化后需刷新兼容证据。详见[本地节点合同](maintenance/local-vector-balancing.md)。
