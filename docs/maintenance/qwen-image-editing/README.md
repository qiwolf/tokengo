# Qwen Token Plan 文生图与图像编辑

`qwen-image-3.0-pro` 的两条接口均使用 TokenGo Bearer Key。来源需配置千问 Token Plan 的该模型映射。

- `POST /v1/images/generations` 接收 JSON，字段为 `model`、`prompt`、`size`，可选 `n=1`、`response_format=url`。
- `POST /v1/images/edits` 接收 multipart 表单。使用同样的文本字段，通过 `image` 或 `image[]` 上传 1 至 3 张 PNG、JPEG 或 WebP 文件。每张文件最多 8 MiB。
- 支持 `1024x1024` 和 `2048x2048`，每次返回一张图片。默认 1024×1024，图片链接在 `data[0].url`。

```sh
curl https://tokengo.example/v1/images/edits \
  -H "Authorization: Bearer $TOKENGO_API_KEY" \
  -F 'model=qwen-image-3.0-pro' \
  -F 'prompt=把图中的红色改为蓝色' \
  -F 'size=1024x1024' \
  -F 'image[]=@reference.png'
```

## 计价

1K 输出单价沿用该渠道模型的 `image` 单位价格。管理员通过 `GET/PUT /api/image-pricing/{channel}` 读取或设定补充费率，`input_micro_per_image` 为每张参考图的 CNY 微元费率，`output_2k_micro_per_image` 为每张 2K 输出的 CNY 微元费率。启用编辑需要有效的输入图费率，启用 2K 需要有效的 2K 输出费率。

按上游实际返回的输入数和输出数自动结算。账本对每次请求保留一笔记录，图片用量仍为输出张数，来源快照包含输入和输出各自用量、费率及扣费。计量无法核实时，账本记录用量未知。管理员计价选项 API 的 `automatic_settlement_scopes` 列出已配置的模式和尺寸。
