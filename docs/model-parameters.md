# 模型参数与客户端配置 · Model parameters and client configuration

本页说明准备发行的 **v0.34.0-qiwolf.36** 中的参数展示与 API 扩展。`.36` 仍待正式发布；最近已核实的正式版为 [v0.34.0-qiwolf.35](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.35)。运行补丁、测试及公开发行分别记载，不能互相替代。

[项目首页](../README.md) · [English home](../README.en.md) · [中文指南](guide.zh-CN.md) · [English guide](guide.en.md) · [验收状态](acceptance-status.md)

## 在控制台查看

普通用户“我的空间”首屏有“模型参数”按钮和“模型参数 · 已授权调用模型”折叠区，位于用量与账本明细之前。展开后可查看模型旁的 **ⓘ 参数**。管理员“模型”页复用相同参数组件。桌面可悬浮或键盘聚焦，手机可点击；点击可固定/关闭，`Esc` 关闭。内容可选取，窄屏内换行。

页面仅显示当前身份已授权的模型。参数展示本身不授予调用权限，也不会发起模型推理。管理员、用户会话和某把 Key 的来源授权可能不同，因此同一模型在这些身份下的保守汇总也可能不同。

文本模型显示实际有依据的上下文、输入、原生输出参数及推理档位。向量、重排、工具、音频、图像和视频按用途显示已保存的专用指标，不套用一组文本思考/输出字段。没有依据的数值保持未知；用途不适用和缺少证据不是同一种状态。

## 从 API 读取

使用网关 Key 请求 `GET /v1/models`，扩展位于 `data[].model_parameters`。普通用户控制台从 `GET /api/account/keys` 的 `model_metadata[].model_parameters` 读取同一套投影逻辑，但按会话权限过滤。Key 比用户授权更窄时，两份结果可以合理不同。

以下例子只读取模型目录。通过自己的受保护方式设置 `TOKENGO_API_KEY`，不要把真实 Key 写进示例文件或提交源码。

```sh
export TOKENGO_BASE_URL='http://127.0.0.1:3160/v1'
: "${TOKENGO_API_KEY:?Set the gateway key in your environment first}"
curl --fail --silent --show-error "$TOKENGO_BASE_URL/models" \
  -H "Authorization: Bearer $TOKENGO_API_KEY" \
  | python3 -c 'import json,sys; d=json.load(sys.stdin); print(json.dumps([{ "id":m["id"], "model_parameters":m.get("model_parameters") } for m in d.get("data",[])], ensure_ascii=False, indent=2))'
```

`model_parameters` 是 TokenGo 的可选扩展，不属于所有第三方客户端都会处理的固定 OpenAI 模型目录字段。 目录会默认返回此扩展；严格拒绝未知字段的旧客户端可能需要更新解析器。2026-10-18记录过`auto`用途/字段解析兼容问题，本版未对该历史客户端完成端到端复验，不能保证它接受新字段。客户端可能读取模型名却忽略参数；需要时按控制台说明手工配置。客户端填值仍须符合请求协议、所选来源及模型的实际限制。

### 字段如何解释

| 字段 | 含义与使用边界 |
| --- | --- |
| `kind` | 已记录的用途，如 `chat`、`embeddings`、`rerank`、`tools`、`audio`、`image`、`video`。不是按模型名称猜出的能力。 |
| `protocol` / `protocols` | 当前来源的首个原生协议 / 原生协议列表。多来源只保留共同明确的值；不能用它推导任意协议转换均可行。 |
| `context_window` | 当前投影选择的上下文值。它可能来自人工设置、目录或规格；查看 `context_evidence` 与并列声明，不能将其一律称为容量实测。 |
| `context_limits.manual` | 人工确认的上下文设置。保留现有优先级，但人工设置较大不等于供应方保证更大窗口。 |
| `context_limits.source_declared` | 已保存来源目录的上下文声明。与人工值不同的情况下两者均保留，便于核对。 |
| `max_input_tokens.thinking_on` / `.thinking_off` | 有依据的模式输入界限。通用输入声明可能以两个相同值兼容表示；相同值不证明模型支持思考。未知为 `null`。 |
| `output_limits` | 已匹配的模式输出合同，如千问 Chat 的 `max_tokens` 与 `max_completion_tokens`，含模式值和 `semantics`。未知、不适用时不生成一组假定的文本输出上限。 |
| `output_parameters` | 已精确匹配官方来源、型号和原生协议的字段上限，项目含 `field`、`max_tokens`、`semantics`、`source`。这里的 `max_tokens` 是记录的数值，不是要求所有 API 都发送同名字段；发送字段取 `field`。 |
| `source_limits.max_input_tokens` / `.max_output_tokens` | 来源目录经现有读取器规范化后的声明。输入槽可能由目录的上下文字段填入，不能当成供应方独立声明的输入 cap；输出槽也不自动获得某个原生字段的计数语义。 |
| `admission_bounds.max_input_tokens` / `.max_output_tokens` | 本地输入/输出预留配置，服务端据其参与准入和保守预留。它们不是上游 API 字段上限，也不是价格参考值。 |
| `usage_references.input_tokens` / `.output_tokens` | 模型规格中的用量参考，供价格与估算使用。不是能力上限，不能拿它填补未知 cap。向量/重排输出参考可为 `0`。 |
| `metrics` | 有单位的已保存指标，形如 `embedding_dimensions: {"value": 1024, "unit": "dimension"}`。只按指标自身含义使用；运行时 `n_embd` 不自动转换成嵌入 API 输出维度。 |
| `reasoning` | 支持档位、参数路径 `effort_wire`、思考模式及默认值。`default_effort` 与 `upstream_default` 分别保留配置默认和已知服务商默认；省略客户端字段不等于要求关闭思考。 |
| `source_variants` | 对当前身份允许的来源映射生成匿名参数投影并去重。它不是渠道清单，不能用于选择或访问隐藏来源；去重后条目数也不等于物理来源数。 |
| `constraints` / `evidence` / `context_evidence` | 使用限制、来源类别及证据边界。`live_capacity_verified: false` 明确表示参数展示没有证明极限容量。 |

`semantics: "answer_only"` 表示仅回答 Token；`"total_output"` 表示思考与回答总量。缺少语义时保持未知，不能只因两个字段都带 `tokens` 就互换。

### 多来源、未知与动态入口

同一对外模型的多个可用来源先按用户、Key 和来源权限过滤，再汇总。数值或字段含义只有共同明确时才保留；不同值、一个已知而另一个缺失，都不能把已知值覆盖到公共未知项。推理档位及协议列表保留交集。

存在差异时，页面以“来源 1 / 来源 2”分别显示已知参数和缺少声明，API 保留匿名 `source_variants`。这些投影不含源 URL、凭据、内部上游名或渠道身份。客户端仍应遵守所有可能来源的已知约束；单一来源的较大值不能作为整个路由的统一保证。

- **未知**：当前权限范围内没有足够一致的依据，返回 `null`、空列表或未知状态；不表示一定不支持。
- **不适用**：用途不是文本生成时，不在页面套用文本输出或思考控件；仍可展示相应时长、维度、文档数等指标。
- **动态入口**：`auto` 及不能给出固定执行模型的虚拟入口使用动态说明，不能以其一次选中的来源生成固定容量承诺。

## 千问新渠道自动匹配

无需手工填参数档案，程序可精确识别以下官方 Chat 基础地址及其尾部斜杠：

- `https://maas.qianwenaiapi.com/compatible-mode/v1`
- `https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1`

已有来源和以后新增同地址来源共用内置规则。`qwen3.8-max`、`qwen3.8-flash` 与 `qwen4-max` 等已收录精确型号按各自合同处理；已明确的目录和管理员设置保留优先级，`native` 等显式覆盖仍生效。相似域名、自建中转、未来型号和仅有品牌名称不能自动获得官方能力。

| 型号 | 活跃推理档位 | 输出计数 |
| --- | --- | --- |
| Qwen3.8 Max / Flash | `low` / `medium` / `xhigh` | `max_tokens` 仅限回答；`max_completion_tokens` 含思考与回答，不能通用互换。 |
| Qwen4 Max | `low` / `high` / `xhigh` | 两个字段都计思考与回答；开启思考上限262144，关闭上限131072。 |

`none` 是关闭思考兼容值，与省略和服务商默认不同。`reasoning_effort` 与 `thinking_budget` 不可同时设置。在已实测的 Token Plan 精确端点及三个型号上，`enable_thinking=false` 与非 `none` 的 `reasoning_effort` 冲突会提前拒绝，不通过删字段来“适配成功”。这项产品实测约束不扩展到所有 DashScope 来源。

文档补充档位通过 `documented_levels` 与上游声明分开记录；不伪装成当前账号调用验证。Qwen 图像生成与语音识别需要专用接口，没有因为出现在目录就变成 Chat 已支持。详见[千问自动匹配](maintenance/qwen-auto-parameters-20261130/README.md)和[上下文与输出控制](maintenance/qwen-context-output-20261130/README.md)。

## 视觉与 Key 范围

图片输入能力是独立的模型映射设置，不因选择推理档位而自动丢失。视觉检查使用来源实际配置的原生协议；目录视觉声明、人工开关和一次真实识图结果分别记录。人工关闭不能被一次目录刷新冒充为重新确认开放。

Key 参数查询只显示它有权调用的模型和来源投影。原生视觉入口通过不代表任意跨协议图片转换都可行，模型参数展示也不证明图片内容一定被正确理解。操作说明见[协议矩阵](protocol-routing-matrix.md)与[模型兼容清单](provider-verification-checklist.md)。

## 已有证据与验收边界

千问三型号自动匹配、新建来源/别名及误匹配边界已有自动回归，指定生产来源完成过合成小请求；参数首屏、管理员/普通用户授权、桌面1440和手机宽度390、字段与来源差异已有实际页面及 API 收据。通用参数展示核查还区分了官方文档、账户目录、匿名目录、人工设置与本地运行时元数据，见[参数覆盖专项](maintenance/model-parameter-coverage-20261130/README.md)。

这些证据不代表所有供应商、账号、协议组合或最大输入/输出已经压测。Chromium 的手机宽度检查不等于真机 Safari。新标签 CI、原生/容器公开资产及发行验证以 [.36 发行说明](releases/v0.34.0-qiwolf.36.md)与[验收状态](acceptance-status.md)的实际收据为准；不能把现网补丁收据替代为公开发行完成。

## English reference

The ordinary user's portal provides **Model Parameters** before usage history, with the same ⓘ component used by administrators. Desktop hover/focus and mobile click expose selectable facts; click pins/closes and `Esc` dismisses the panel. No inference runs merely to view metadata.

Gateway clients read `GET /v1/models` → `data[].model_parameters`. The portal uses `GET /api/account/keys` → `model_metadata[].model_parameters`, with the user's session grants. A more restricted Key may receive a different projection. The directory returns this extension by default. Legacy clients that reject unknown fields may need parser updates; the historical strict client has not been retested end to end. Third-party clients may ignore this optional extension; copy verified values manually when necessary. Use the environment-based, read-only `curl` example above; it contains no real key.

| Field | Meaning |
| --- | --- |
| `context_window`, `context_limits.manual`, `.source_declared` | The selected window, its manual setting and saved source declaration. A larger manual value does not prove larger upstream capacity; differing values remain visible. |
| `max_input_tokens`, `output_limits` | Known input and mode-specific output controls. Equal input values may represent a general input declaration and do not establish thinking support. Answer-only and total-output semantics remain separate. |
| `protocol` / `protocols`, `output_parameters` | Primary/native protocols and exact documented native field ceilings. In each output record, `field` is the API parameter name; `max_tokens` is its recorded numeric ceiling. |
| `source_limits` | Normalized catalog declarations. The input slot may originate from a context field; it does not prove an independent input cap. No native output-field semantics are inferred from the generic output slot. |
| `admission_bounds` | Local admission/reservation configuration, not upstream API caps. |
| `usage_references` | Pricing/usage references, never a substitute for missing capacity limits. |
| `metrics`, `kind` | Saved, unit-bearing task metrics. Embedding/rerank/tools/audio/image/video models do not inherit text-generation controls. A runtime's `n_embd` alone does not establish embedding API output dimensions. |
| `reasoning` | Levels, native effort path, thinking modes and separately recorded configured/provider defaults. Omission is different from explicit `none`. |
| `source_variants` | Permission-filtered, deduplicated anonymous parameter projections. Different or missing values remain unknown in the common projection; lists use the common intersection. Source URLs, credentials and internal targets are excluded. |
| `evidence`, `context_evidence`, `constraints` | Provenance, restrictions and verification scope. `live_capacity_verified: false` is not a completed maximum-capacity test. |

Unknown means insufficient consistent evidence, not necessarily unsupported. Inapplicable controls are hidden according to the recorded task kind. Dynamic/virtual entry points without a fixed execution model do not advertise one fixed capacity. Anonymous variants retain missing declarations rather than filling one source's unknowns from another source's known values.

Exact official Qwen platform and Token Plan Chat URLs are recognized automatically for existing and newly created sources, without copying a private database patch. Known model-specific rules and documentary reasoning levels retain upstream declarations, explicit profile overrides and manual settings. Qwen3.8 Max/Flash use `low/medium/xhigh`; Qwen4 Max uses `low/high/xhigh`. Qwen3.8 `max_tokens` is answer-only, whereas Qwen4's two output fields count thinking plus answer. The observed Token Plan off-toggle/active-effort conflict is restricted to the exact tested endpoint and models. Media-generation/transcription APIs and future models are not inferred from names.

Vision is an independent mapping setting and probes follow the configured native protocol. A catalog claim, an administrator toggle and a successful real image request are distinct evidence. Native vision success does not grant arbitrary image protocol conversion.

Existing targeted regression, API and browser receipts are documented in the linked maintenance records. Small live requests do not prove 1M-input or 131k/262k-output limits. Mobile-width Chromium is not a real-device Safari test. The `.36` public release remains pending until its exact CI and artifact receipts are recorded; historical `.35` assets retain their original status.
