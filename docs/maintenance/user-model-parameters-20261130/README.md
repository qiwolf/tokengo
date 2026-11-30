# 用户模型参数展示与 API（2026-11-30）

状态：实现和必要回归通过，构建及生产浏览器/API验收进行中。

普通用户“我的空间 → 已授权调用模型”的“ⓘ 参数”显示可用于手工配置的上下文、思考开关两种模式的输入/输出边界、输出计数语义与推理档位。悬浮或聚焦可查看，点击固定/关闭，Escape关闭，手机点击后在卡片内展开。未知值明确显示未知，不按模型名猜测，也不以价格/用量参考值充当输出参数上限。

## 客户端读取

```sh
curl https://api.qlf.net.cn/v1/models \
  -H "Authorization: Bearer $TOKENGO_API_KEY"
```

每个模型的新增扩展字段为`model_parameters`。原有OpenAI模型列表形状与`specifications`保留；没有将文档标称写成顶层已确认渠道窗口。相同数据也由已登录普通用户的`GET /api/account/keys`通过`model_metadata`数组提供，旧`models`名称数组保持兼容。

| 字段 | 含义 |
| --- | --- |
| context_window | 可用于手工配置的上下文元数据；见evidence.source区分依据 |
| max_input_tokens.thinking_on / thinking_off | 开/关思考时最大输入；null表示未知 |
| output_limits.max_tokens / max_completion_tokens | 原生字段各自的thinking_on/off上限与semantics |
| semantics | answer_only只算回答；total_output算思考与回答总量；null未知 |
| reasoning.levels | 可表达的推理档位；空数组表示未知或无一致档位 |
| reasoning.default_effort | 当前配置的默认档位，null表示未提供一致默认值 |
| constraints | 配置时需遵循的已知约束 |
| evidence.source | 官方文档/来源声明/人工设置/模型规格/多来源/未知等依据 |
| evidence.live_capacity_verified | 本接口不冒充容量压测，false |

metadata按用户或Key已授权且可用的候选汇总。一个候选未知或参数语义冲突时保持未知；推理档位取交集，不公开内部渠道、目标、地址或凭据。auto和虚拟入口由实际路由决定，未知保留。单个Key可能比用户账号范围小，因此网页的用户级参数和受限Key返回值可能不同。

“API已提供”与“客户端会自动使用”分别验收。[OpenAI标准模型列表](https://developers.openai.com/api/reference/resources/models/methods/list)没有规定上下文与输出上限字段。本接口以扩展字段提供信息；客户端若忽略扩展，需根据界面手工配置。没有指定客户端名称/版本时，不宣称所有客户端均会自动应用。

## 验收

代码编辑与Git留Mac；build-test独立目录`/srv/build/tokengo-model-parameters-20261130`运行必要服务端/Web测试、Linux和WASM构建。命令、源码哈希、日志、产物、真实普通用户与Key读回、浏览器截图回收到Mac项目`review/model-parameters-20261130`。

本轮build-test服务端库658通过、4项既有忽略，相关7项集成目标共86通过（含5项新增模型参数HTTP回归）；Web231通过。新增字段缺失的原始3项失败复现保留。
