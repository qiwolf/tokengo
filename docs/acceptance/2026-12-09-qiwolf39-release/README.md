# v0.34.0-qiwolf.39 正式发行与验收

北京时间 2026-12-09 10:04:07 发布。发行源码 `cbcffbd1cb8499fb0dfa97685ff8413f37417cbc`，数据库 schema 51。[GitHub Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.39) · [主分支 CI](https://github.com/qiwolf/tokengo/actions/runs/48207583036) · [发行 CI](https://github.com/qiwolf/tokengo/actions/runs/48207861016)

- 精确发行提交的 Rust 工作区测试 1845 通过、0 失败、15 忽略。Web WASM 检查和大历史查询回归通过。
- 发行 CI 从同一提交构建 Linux x86_64 原生包、WASM 和 Linux amd64 容器，并通过隔离容器生命周期、数据持久化和 GHCR 镜像运行检查。
- 在 build-test 复核九项公开附件、原生包和离线容器校验和、发布清单的提交与 schema，以及匿名拉取的 GHCR 镜像架构和源码标签。随后隔离启动公开原生包和 GHCR 镜像，核对健康检查和两个图片路由的鉴权响应。
- 针对发行提交同步源码后，build-test 的 28 项路由测试、8 项计价 API、3 项生图和 6 项按量结算测试通过。文生图、编辑、扣费和计价范围的生产实测来自先行补丁。

镜像摘要为 `ghcr.io/qiwolf/tokengo@sha256:5f248b13e73e4642bf10e1684faf2e98a481d57cff1f756f51a854f2ed67c402`。

## 公开附件

- [compose.yaml](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/compose.yaml)
- [container-deployment.md](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/container-deployment.md)
- [container.env.example](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/container.env.example)
- [image-SHA256SUMS](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/image-SHA256SUMS)
- [image-manifest.json](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/image-manifest.json)
- [registry-image.txt](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/registry-image.txt)
- [tokengo-cbcffbd1cb84-linux-x86_64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/tokengo-cbcffbd1cb84-linux-x86_64.tar.gz)
- [tokengo-cbcffbd1cb84-linux-x86_64.tar.gz.sha256](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/tokengo-cbcffbd1cb84-linux-x86_64.tar.gz.sha256)
- [tokengo-cbcffbd1cb8499fb0dfa97685ff8413f37417cbc-linux-amd64.tar.gz](https://github.com/qiwolf/tokengo/releases/download/v0.34.0-qiwolf.39/tokengo-cbcffbd1cb8499fb0dfa97685ff8413f37417cbc-linux-amd64.tar.gz)
