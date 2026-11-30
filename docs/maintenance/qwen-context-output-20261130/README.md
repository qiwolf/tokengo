# 千问上下文与输出上限联动（2026-11-30）

状态：已构建、部署并完成限定范围生产验收。现网运行补丁，不移动已有正式标签和附件。

## 行为

千问官方精确地址和已知Chat型号直接关联1,000,000 Token官方标称上下文，避开models.dev歧义/未下载/过期缓存。明确登记关联继续沿旧规则；管理员容量覆盖、来源声明保持优先，多来源任一未知仍为未知、已知取最小值。文档只补标称层，不伪装为渠道容量实测。

| 型号 | 思考输入 / 非思考输入 | max_tokens / max_completion_tokens |
| --- | --- | --- |
| qwen3.8-max / max-0902 / flash | 983616 / 991808 | 均最大131072；前者仅回答、后者包含思考与回答 |
| qwen4-max | 983616 / 991808 | 思考总量262144，关闭总量131072 |

官方数据是Token，不是UTF-8字节。没有新增模型分词器或百万Token极限测试。网关继续按原有保守估计/来源窗口预留，并由上游按真实token判断输入可用性。

执行预留顺序为显式协议/OAuth配置、当前来源有效声明、精确官方合同文档兜底。输入兜底尊重已确认更小窗口。文档输出范围按n聚合；配置和来源声明原有聚合语义不变。Qwen3.8 answer-only在未知思考预算时保守预留最多393216（131072+262144）；它不是任何原生参数可以填写的cap。显式思考预算和inclusive cap继续按各自语义计算。价格参考字段不冒充来源能力或统一总输出硬限。

通用合同中原生effort优先于enable_thinking，显式原生开关优先于保存的默认档位。准入先投影到来源原生协议；Chat中的其他协议扩展字段不能制造关闭能力。原生图片与支持的文本转换保持，原有图像跨协议转换不支持边界未扩大。不注入新的thinking预算或强行缩小客户端显式cap，既有缺省输出策略保持。

## 验证

build-test独立目录/srv/build/tokengo-qwen-limits-20261130，逐轮同步Mac最新源码并核对文件哈希，产物和日志回收Mac主项目review/qwen-limits-20261130。

657项服务端库通过、4项既有忽略，相关集成75项通过（model_registry另1项真实外网测试既有忽略），Web229项通过。新增失败复现覆盖无缓存/歧义目录、新建与别名来源、上界、预留、n、默认值、原生字段和转换投影。一次新增图片转换测试误假设既有能力，触发现有明确拒绝；按支持范围改为验证文本转换、原生图片、图片转换拒绝后，完整受影响8项集成通过。生产代码在该测试修正前后哈希相同，其余已通过检查复用，未重复累加测试数。

文档依据：
- https://platform.qianwenai.com/docs/models/qwen3-8-max
- https://platform.qianwenai.com/docs/models/qwen3-8-flash
- https://platform.qianwenai.com/docs/developer-guides/getting-started/latest-model
- https://platform.qianwenai.com/docs/api-reference/chat/openai-chat
- https://docs.qwencloud.com/changelog/api-compatibility-upgrade-notice

Token Plan账号权益、协议、区域和真实极限仍独立；小请求成功不能代替1M输入或131k/262k输出极限验收。

## Token Plan 实际来源约束

来源68实际返回：在精确Token Plan端点，qwen3.8-flash、qwen3.8-max、qwen4-max的enable_thinking=false与非none reasoning_effort冲突，上游拒绝。网关为这三个已实测型号提前拒绝并展示独立live_source_rejection证据；不删除用户字段，不扩展到旧DashScope、按量端点或未实测快照型号。合法高推理请求省略关闭开关。最初实测失败及复核记录保留于09/09a证据，最终部署复验另存09b。

## 最终部署收据

现网源码`5c3a5145f2193068a12875bea9c9fe150aa1c8de`，二进制SHA256 `30bdd8f1affa75a92a3f06f51f6868620f480cccaa23fd3efb16a69326352033`。来源68管理API确认三型号官方标称1M及输出合同；1440/390宽度6个页面场景通过，最终补丁74个Web源文件哈希未变。最终11次来源调用全部符合预期：5合法200、6本地400，数据库只有5次上游尝试且均来源68/200。测试密钥149/150/151已停用。11类保存配置哈希保持，schema51无需迁移；冷备份权限0700/0600。

后续来源约束补丁在build-test追加20项Qwen库+3项组合回归及最终Linux构建通过；复用未变Web检查。精确源码、命令、日志、失败复现、归档和11次读回收据见Mac项目`review/qwen-limits-20261130/修复与验收记录.md`及同级evidence。回滚目标`/opt/tokengo/releases/qwen-limits-8a3655c00477-ce33a174`，切换程序并重启，保留当前业务数据库。
