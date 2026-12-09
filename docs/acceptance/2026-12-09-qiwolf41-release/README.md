# v0.34.0-qiwolf.41 正式发行与验收

北京时间 2026-12-09 21:09:46 发布，发行源码 `1ba3d4e5a26fd7e4e044d99c87fbbaa7d0df04ae`，数据库 schema 52。[GitHub Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.41) · [主分支 CI](https://github.com/qiwolf/tokengo/actions/runs/48306640530) · [发行 CI](https://github.com/qiwolf/tokengo/actions/runs/48306760596)。

- 主分支 CI 对精确发行提交执行了 Rust 工作区测试，1852 项通过、0 项失败、15 项忽略。Web WASM 检查和大历史查询回归通过。
- 发行 CI 构建了 Linux x86_64 原生包、WASM 面板和 Linux amd64 容器。隔离容器的生命周期、数据持久化及发布镜像检查通过。
- build-test 核对了九项公开附件、原生包和离线镜像的校验和、原生清单的提交与 schema、GHCR 镜像摘要与源码标签。隔离启动公开原生包和 GHCR 镜像后，健康检查成功，两条图片路由均拒绝未认证请求。公开原生包另行验证同一把 KEY 的 RPM 可以清空、恢复和调高，重新读取后仍保留原模型授权，超过账号上限返回 403。
- build-test 针对发行源码执行 52 项定向回归和 10 项打包测试，覆盖 KEY 限流继承、账号与父 KEY 限流、渠道探测及撤销的会话无法继续保存结果。先行生产补丁已完成公网 KEY 限流保存与读回。

GHCR 镜像摘要为 `ghcr.io/qiwolf/tokengo@sha256:ebf737bdb50262f3297b0de593fe80d275e4ead265ee2eb1c0116236c44b9cb8`。

## 公开附件

- [compose.yaml](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/compose.yaml)
- [container-deployment.md](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/container-deployment.md)
- [container.env.example](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/container.env.example)
- [image-SHA256SUMS](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/image-SHA256SUMS)
- [image-manifest.json](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/image-manifest.json)
- [registry-image.txt](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/registry-image.txt)
- [tokengo-1ba3d4e5a26f-linux-x86_64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/tokengo-1ba3d4e5a26f-linux-x86_64.tar.gz)
- [tokengo-1ba3d4e5a26f-linux-x86_64.tar.gz.sha256](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/tokengo-1ba3d4e5a26f-linux-x86_64.tar.gz.sha256)
- [tokengo-1ba3d4e5a26fd7e4e044d99c87fbbaa7d0df04ae-linux-amd64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.41/tokengo-1ba3d4e5a26fd7e4e044d99c87fbbaa7d0df04ae-linux-amd64.tar.gz)
