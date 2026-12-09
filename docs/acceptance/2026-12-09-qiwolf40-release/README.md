# v0.34.0-qiwolf.40 正式发行与验收

北京时间 2026-12-09 19:30:12 发布，发行源码 `ea7a5382cfafb0423e419dafbf37e03ace66bd43`，数据库 schema 52。[GitHub Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.40) · [主分支 CI](https://github.com/qiwolf/tokengo/actions/runs/48289418987) · [发行 CI](https://github.com/qiwolf/tokengo/actions/runs/48289571556)。

- 主分支 CI 对精确发行提交执行了 Rust 工作区测试，1850 项通过、0 项失败、15 项忽略。Web WASM 检查和大历史查询回归通过。
- 发行 CI 构建了 Linux x86_64 原生包、WASM 面板和 Linux amd64 容器。隔离容器的生命周期、数据持久化及发布镜像检查通过。
- build-test 核对了九项公开附件、原生包和离线镜像的校验和、原生清单的提交与 schema、GHCR 镜像摘要与源码标签。隔离启动公开原生包和 GHCR 镜像后，健康检查成功，两条图片路由均拒绝未认证请求。公开原生包另行验证普通用户可以改变管理员代建 KEY 的模型，重新读取后仍保留选择，越过账号授权返回 403。
- build-test 针对发行源码执行 30 项定向回归和 10 项打包测试，覆盖 KEY 管理、schema 迁移、自建兼容图像路由及渠道超时。真实上游图片和 KEY 公网验收来自先行生产补丁。

GHCR 镜像摘要为 `ghcr.io/qiwolf/tokengo@sha256:6c308758bd3c599e77f050292f1abfdcf642517781df7b99f985351cb364d5a0`。

## 公开附件

- [compose.yaml](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/compose.yaml)
- [container-deployment.md](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/container-deployment.md)
- [container.env.example](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/container.env.example)
- [image-SHA256SUMS](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/image-SHA256SUMS)
- [image-manifest.json](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/image-manifest.json)
- [registry-image.txt](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/registry-image.txt)
- [tokengo-ea7a5382cfaf-linux-x86_64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/tokengo-ea7a5382cfaf-linux-x86_64.tar.gz)
- [tokengo-ea7a5382cfaf-linux-x86_64.tar.gz.sha256](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/tokengo-ea7a5382cfaf-linux-x86_64.tar.gz.sha256)
- [tokengo-ea7a5382cfafb0423e419dafbf37e03ace66bd43-linux-amd64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.40/tokengo-ea7a5382cfafb0423e419dafbf37e03ace66bd43-linux-amd64.tar.gz)
