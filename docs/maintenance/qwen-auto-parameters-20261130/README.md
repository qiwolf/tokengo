# 千问新平台参数自动匹配修复（2026-11-30）

状态：源码修复、build-test回归、Linux/WASM构建及生产验收完成。此为现网运行补丁，不移动既有正式标签或公开发行附件。

## 问题与行为

千问 Token Plan 新地址原先被判为 unknown，上游模型目录又未声明推理档位，导致已有和新建接入均缺少自动参数匹配。现在精确识别 `maas.qianwenaiapi.com/compatible-mode/v1` 和 `token-plan.maas.qianwenaiapi.com/compatible-mode/v1`，包括尾部斜杠，并保留显式 native/其他参数档案覆盖。相似域名、自建代理和未知新型号不会凭名字获得能力。

仅在 Chat 官方合同匹配且目录未声明档位时，三个精确文本型号使用官方文档补充：

| 型号 | 可选档位 | 服务商默认 |
| --- | --- | --- |
| qwen3.8-max / qwen3.8-max-0902 / qwen3.8-flash | none / low / medium / xhigh | xhigh |
| qwen4-max | none / low / high / xhigh | high |

`none` 为关闭思考兼容值。官方文档依据通过独立 `documented_levels` 字段保留；不伪造成上游目录声明或当前账号实测。保留未指定默认值，客户端原生兼容别名、管理员追加/覆盖继续有效。过期、冲突和明确不支持的目录记录不被文档兜底覆盖。

Qwen4 增加精确 Chat 预算、工具和角色规则：`max_tokens` / `max_completion_tokens` 均包含思考和回答，思考开启上限262144、关闭上限131072；正整数 `thinking_budget` 与 `reasoning_effort` 互斥。旧Qwen3.8的answer-only `max_tokens`规则保持。原始推理历史和扩展字段保留，不静默删参或降档。Qwen4 未扩大为 Messages/Responses 合同。

图像生成和语音识别型号使用各自原生接口，未被标记为文本 Chat 已支持；此补丁未实现专用媒体接口或其计量。

## 验证

执行主机 build-test，独立源码副本 `/srv/build/tokengo-qwen-auto-20261130/source`。每轮同步Mac未提交修改及新增测试、核对逐文件SHA256，日志和产物回收至项目 `review/qwen-parameters-20261130/`。

- 修改前定向回归：6项按预期失败、4项通过。
- 服务端库649项通过、4项既有忽略；相关集成61项通过，其中3项管理API新建来源/再次添加/上游别名及误匹配边界测试。
- 最终别名边界修改后，推理模块28项通过。
- Web库228项通过，包括官方基础档位在人工追加后保留及证据标签正确性。
- 生产原有来源自动匹配；build-test上的真实浏览器确认三个型号的档位、官方文档标签及服务商默认，未点击保存，无页面异常。
- 公网真实合成调用12次全部返回HTTP 200及预期READY：Mac外部客户端6次（none/low），build-test 6次（none与3.8 medium/4 high），数据库核对12次均由来源68执行，两个专用临时Key已停用。
- 原渠道、模型映射、推理人工设置、服务商关联及上游凭据的切换前后哈希一致；schema51未变。这里只验证了上述文本型号、档位和小请求，没有扩大为所有参数组合、长上下文或所有账号实测。

## 来源

- https://platform.qianwenai.com/docs/developer-guides/clients-and-developer-tools/chatbox
- https://platform.qianwenai.com/docs/api-reference/chat/openai-chat
- https://docs.qwencloud.com/changelog/api-compatibility-upgrade-notice
- https://platform.qianwenai.com/docs/token-plan/best-practices/integration-overview

## 生产收据与回退

- 代码提交：`401eb7a58bf8c7cc14b39a363fd770611e185326`。文档收据后续提交不改代码。
- Linux服务端SHA-256：`004c84aa6c45ebf5693b6884215b0f4a4838b73bd523583de5a9b0f6ba2b4a49`。
- 运行目录：`/opt/tokengo/releases/qwen-auto-401eb7a58bf8-c3aaa121`。
- 前版目录：`/opt/tokengo/releases/responses-custom-tool-87f3a3f93954-8ac4d1cf`。
- 停服冷备：`/var/backups/tokengo/qwen-auto-20261130T121404Z/tokengo.db`，目录0700、数据库0600。
- 程序回退只切current符号链接并重启，保留当前业务数据库；已有新写入后不得直接覆盖冷备。
- 本地交付：主项目 `review/qwen-parameters-20261130/` 的产物、完整执行日志、源码哈希、API快照和浏览器截图。已有正式标签和公开附件保持原样，未发起新公开版本发布。
