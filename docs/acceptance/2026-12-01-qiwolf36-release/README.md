# qiwolf.36 发行与公开制品验收

**已正式发行并完成公开制品独立核验。** 北京时间2026-12-01 01:18:01 +08:00发布[GitHub Release](https://github.com/qiwolf/tokengo/releases/tag/v0.34.0-qiwolf.36)，非draft、非prerelease。发行标签`v0.34.0-qiwolf.36`对应源码`4c9eee68a6000e10f3293548a5dd1ecab2f9ff15`；程序`0.34.0-qiwolf.36`、schema51。标签及附件未移动或替换，包内文档保留构建时准备快照；主分支和Release正文后补本收据。

[精确源码main CI](https://github.com/qiwolf/tokengo/actions/runs/46466517809)和[标签发行流程](https://github.com/qiwolf/tokengo/actions/runs/46469262326)均成功。main原生工作区1840通过、0失败、15项既有忽略，MinerU Python13通过，WASM检查和5项显式规模门禁通过。发行流程另通过部署Python10、容器配置Python3、Linux原生/WASM构建、包校验及容器持久化检查；各层数量不跨范围累加。build-test在推送修复前以相同四线程完整验证1840/0/15与Python13，测试快照全部1275文件与发行提交核对一致。

## 公开附件与来源身份

9项附件匿名重新下载，逐项官方size/digest、原生SHA256及image-SHA256SUMS一致。原生CLI、server、包内855份docs、SQL43—51（无48）及组合迁移文件、Web静态资源均与精确标签/包内清单一致。原生tar SHA256为`b14ad4674ec288f13d04a0d0cc5b80580c4469dce5e88a31ea22e777744931b8`，server为`dafda8813cf218f68cacb508bb38578489aead2f6bcd14ed6f1ed66d38350ff7`，CLI为`d44944364a28585d2f9cd5389512be71d3865d4800cf62ed687fa713fae46e49`。

| 附件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `compose.yaml` | 797 | `4dc43928864c000f6301a764c688eaecb2b8db9e0bd40f0820374ce022d95296` |
| `container-deployment.md` | 18148 | `f149308ab5e8dfd8e28edc0faab1c5944dcd3d0a9ae503e98cbf090a168ae8c6` |
| `container.env.example` | 316 | `5719f373c3e78bf5b75a9eac193af05b9e96c1c9dff18218d54e320d3c0caed4` |
| `image-manifest.json` | 199 | `c8ae248fdffb4c3c91656bf07f9da8ea4ce3e979e8730ee593919ff9c34dcffa` |
| `image-SHA256SUMS` | 564 | `03a8a6362c65a08cc6a8a902a714820d7e5152a177d4f1266df0a1e409b1020f` |
| `registry-image.txt` | 95 | `f98d97fbcc71f5baddeebb1d0a788616f8c088214663264b21dba4663625a8aa` |
| `tokengo-4c9eee68a600-linux-x86_64.tar.gz` | 36181847 | `b14ad4674ec288f13d04a0d0cc5b80580c4469dce5e88a31ea22e777744931b8` |
| `tokengo-4c9eee68a600-linux-x86_64.tar.gz.sha256` | 107 | `64d8dad5ac1610fed65c8accb9e63ef341bb78dfad68e7b2cacdf64f6e101577` |
| `tokengo-4c9eee68a6000e10f3293548a5dd1ecab2f9ff15-linux-amd64.tar.gz` | 41374673 | `ec6bc97f9b83285700191012021fff62fd8afd9076aec06af9ade545e7f7ed5d` |

## build-test隔离运行

直接运行下载的Linux x86_64原生包，CLI/server版本均为.36，migrate-only及运行后schema51、完整性与外键正确；96规格、18别名及19中转差异记录与精确tag种子一致。静态WASM/JS及其他Web文件逐字节HTTP核对，合成Key密文、主密钥0600、DB inode及重启后认证均保留。没有配置可用上游，模型推理0次。

合成schema50形状由本轮新临时51库移除v51列与迁移标记后构造，加入禁用测试来源/映射；公开.36二进制两次migrate-only均成功，原行及迁移历史保留，51仅登记一次，新增`vision_manual_off`默认0。**这是合成50形状升级，不是.35旧二进制或真实生产库回放。**

离线镜像与匿名GHCR按digest拉取为同一image ID，两个入口分别运行精确tag的隔离生命周期smoke，检查启动、WASM、Key、重启及保留同卷重建；临时容器和卷清理。Docker daemon已核对为build-test本机。匿名OCI HTTP还核对版本/commit/digest三引用、配置及8个压缩层长度/摘要。Compose仅config，未以Compose部署生产。

镜像：`ghcr.io/qiwolf/tokengo@sha256:503f802a8ddf1ddc6164782c9ec71f0fab16dde3d5c2dc870f4ae6eeea19f1fe`；image ID：`sha256:e3a18e6f2dd5dda931672b7c42d2cf13ae576b2e2d1edb045266332d689d9e82`。生产仍运行既有`a30f852a81f2`专项补丁，本轮未另行切换为正式.36包。

## 边界与原始回执

未重新调用真实供应商、做极限容量/长稳验证或逐客户端端到端验收；历史严格客户端是否接受默认返回的`model_parameters`扩展仍未复验。当前原生/容器公开QA不执行浏览器交互；原有实际UI收据沿用其原始源码/范围，不改称本版新测。版本、API与升级行为见[版本说明](../../releases/v0.34.0-qiwolf.36.md)、[模型参数](../../model-parameters.md)和[部署](../../deployment.md)。

源码编辑与Git管理在Mac，构建/原生/容器检查在build-test；本地结果位于主项目`review/qiwolf36-release-20261201/`。`evidence/main-ci-success.log`、`release-ci-success.log`、`workspace-summary.json`与`tested-commit.json`记录源码和退出码。公开QA路径`public-qa/evidence/4c9eee68a600/`内保留download-receipt、acceptance原生/迁移/文档结果、registry-full及image-runtime日志；所有生成的日志与公开制品均已取回Mac。没有将生产数据库、真实凭据或测试临时Key提交公开仓库。

## 发行前CI合同修正

候选`4078d4a`的[main CI](https://github.com/qiwolf/tokengo/actions/runs/46460190057)中WASM和大历史门禁通过，原生工作区在proxy集成组136通过/1失败：旧auto目录六字段白名单未包含本版新增的`model_parameters`。build-test按原测试确定复现失败；后续修正保留严格白名单，仅允许该已定义扩展，并补动态入口未知值、空原生cap、用途切换及无内部来源泄漏的断言。没有删除或跳过测试，也没有删除用户要求的API能力；历史严格客户端是否接受新字段仍未复验，已明确记录兼容边界。最终修复提交及其完整CI结果待补。


修复后的最终提交为`4c9eee68a6000e10f3293548a5dd1ecab2f9ff15`；build-test原测失败后完整workspace通过，且该提交main三任务及标签发行流程均通过；没有移动失败候选的标签（它未被标为.36发行）。
