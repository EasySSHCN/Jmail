# website/downloads —— 线上镜像位（非归档源）

- **性质**：本目录是**线上镜像位**，对应服务器 `/www/wwwroot/jmail.cn/downloads/`；**正式归档在 `releases/v0.8.x/`**。
- **入库策略**：发布物二进制**不入库**（`.gitignore` 的 `MIRROR_BIN_OUT_MARK` 段），故本目录只保留历史件与 `SHA256SUMS`。
- **部署取源**：取自 `releases/v0.8.x/`（见 `scripts/deploy-v084.py:30` 的 `LOCAL = …\releases\v0.8.4`）。
- 本目录仅用于**本地预览/离线核对**，不作为部署源；线上缺包时以 `releases/` 为准回补。
- **目录里看不到某版本二进制 ≠ 该版本未发布**：以 `releases/v<ver>/` 与服务器 `/downloads/` 为准；本目录只镜像历史件与 `SHA256SUMS`。
