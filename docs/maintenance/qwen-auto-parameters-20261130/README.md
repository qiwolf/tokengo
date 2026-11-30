# 千问新平台参数自动匹配修复（2026-11-30）

状态：源码修复与 build-test 回归通过；Linux/WASM 构建和生产切换进行中。此为现网运行补丁，不移动既有正式标签或公开发行附件。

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
- 真实来源调用、浏览器页面和生产切换结果待本轮执行后补充，不将以上模拟/静态证据当成上游实测。

## 来源

- https://platform.qianwenai.com/docs/developer-guides/clients-and-developer-tools/chatbox
- https://platform.qianwenai.com/docs/api-reference/chat/openai-chat
- https://docs.qwencloud.com/changelog/api-compatibility-upgrade-notice
- https://platform.qianwenai.com/docs/token-plan/best-practices/integration-overview
