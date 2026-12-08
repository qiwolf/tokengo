# v0.34.0-qiwolf.38 正式发行与验收

北京时间 2026-12-09 01:06:00 发布。发行源码 `1c54810880cb7de4244790c6b12ac2bd00bc90bb`，数据库 schema 51。[GitHub Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.38) · [主分支 CI](https://github.com/qiwolf/tokengo/actions/runs/48109496015) · [发行 CI](https://github.com/qiwolf/tokengo/actions/runs/48109902950)

- 精确发行提交的 Rust 工作区测试 1843 通过、0 失败、15 忽略。Web WASM 检查和大历史查询回归通过。
- 发行 CI 从同一提交构建 Linux x86_64 原生包、WASM 和 Linux amd64 容器，并通过隔离容器生命周期、数据持久化和 GHCR 镜像运行检查。
- 在 build-test 复核九项公开附件、原生包和离线容器校验和、发布清单的提交与 schema，以及匿名拉取的 GHCR 镜像架构和源码标签。
- 针对发行提交同步源码后，build-test 的 28 项路由测试、8 项计价 API 测试和 2 项生图用量测试通过。生产生图、扣费和计价范围来自先行补丁的现场记录。

镜像摘要为 `ghcr.io/qiwolf/tokengo@sha256:a8cc083712577d29500309147a3faaef09fab0298a7ce1a39ef286fdef5142a5`。

## 公开附件

- [compose.yaml](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/compose.yaml)
- [container-deployment.md](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/container-deployment.md)
- [container.env.example](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/container.env.example)
- [image-SHA256SUMS](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/image-SHA256SUMS)
- [image-manifest.json](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/image-manifest.json)
- [registry-image.txt](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/registry-image.txt)
- [tokengo-1c54810880cb-linux-x86_64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/tokengo-1c54810880cb-linux-x86_64.tar.gz)
- [tokengo-1c54810880cb-linux-x86_64.tar.gz.sha256](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/tokengo-1c54810880cb-linux-x86_64.tar.gz.sha256)
- [tokengo-1c54810880cb7de4244790c6b12ac2bd00bc90bb-linux-amd64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.38/tokengo-1c54810880cb7de4244790c6b12ac2bd00bc90bb-linux-amd64.tar.gz)
