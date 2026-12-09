# 自建 OpenAI 兼容图片上游

TokenGo 的两个图片路由可按渠道启用 OpenAI 兼容转发，适用于提供标准同步图片 API 的自建服务。服务上线后，在 TokenGo 添加 API 渠道，Base URL 填写上游 API 前缀（一般以 `/v1` 结尾）。为图像模型配置调用名和上游模型映射，并将调用名授权给对应 Key。上游需要认证时，在渠道里保存上游凭据。

管理员通过 `PUT /api/image-upstream/{channel_id}` 开启该渠道的图片操作，通过同路径 `GET` 读回。

```json
{"generations":true,"edits":true}
```

`timeout_seconds` 可选。省略或填 `null` 时，该渠道沿用 150 秒。填写 1 至 900 的整数可单独调整这一渠道的同步图片请求超时。保存时同时提交两个操作开关。

| TokenGo 入口 | 上游请求 |
| --- | --- |
| `POST /v1/images/generations` | 转发 JSON，按渠道映射改写 `model`，保留 `prompt`、`size`、`quality` 等字段 |
| `POST /v1/images/edits` | 转发 multipart，按映射改写 `model`，保留 `image` 或 `image[]`、`mask` 和其他表单字段 |

两个入口均用 TokenGo Bearer Key。同步响应保留上游的 `data[].url` 或 `data[].b64_json` 及 `usage`。自建渠道可按实际返回张数设定 `image` 单价，没有单价时记录未定价的图片用量。渠道的图片转发开关可在计价选项中查看。建议为自建模型使用独立的 TokenGo 调用名，便于分别授权和核对渠道。

当前验证范围为模拟上游的同步 JSON 文生图和 multipart 图像编辑。模型支持的尺寸、图像格式及扩展参数以实际服务为准。
