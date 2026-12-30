# Skydeck · 多云服务器管理

Skydeck 是用 Rust 编写的 Windows 桌面应用。把阿里云、腾讯云和雨云的服务器放在一张表里，按到期时间排序，查看 CPU、内存、磁盘和网络。其他厂商的机器也可以手动添加。

![Skydeck 首页，展示六台模拟服务器的到期时间与监控指标](docs/dashboard.png)

> 截图为模拟数据。项目包含桌面客户端和可选的 Windows / Linux 探针，使用 [MIT 许可证](LICENSE)。

## 快速开始

在 Windows x64 上安装支持 Rust 2024 的 Rust 工具链和 MSVC 构建工具。在项目根目录运行以下命令即可启动桌面端。只使用云 API 时，无需构建探针。

```powershell
cargo run --release --locked --bin skydeck
```

1. 打开「云账号 → 添加云账号」，按界面里的厂商教程创建只读密钥并保存，点击「一键导入」。也可在首页点「添加服务器」，手动填写到期日。
2. 蓝色资源条和网速箭头代表云端数据，绿色代表探针，横线表示暂无数据。点击服务器可查看每项指标的来源、采样时间及权限提示。
3. 如果云端没有提供某些指标，可以[构建内置探针的桌面版](#从源码构建)，再为需要的机器[单独配对](#需要补充指标时)。

## 本地数据与升级

- 默认在可执行文件旁保存服务器清单 `servers.json` 和账号库 `servers.vault`。Windows 使用 DPAPI 保护账号库。用 Cargo 运行时，建议提前把环境变量 `SKYDECK_FILE` 指向构建目录以外的持久化 JSON 路径，以免清理编译产物时丢失数据。
- 升级前先等待导入与配对完成，退出旧版，备份数据。用同一 Windows 用户和原数据路径启动新版，即可沿用台账和账号。请勿把真实台账、密钥、配对 ZIP 或 `agent.json` 放进公开仓库、截图或问题反馈中。
- 窗口最小化后继续同步。退出程序会停止同步和接收上报，下次启动时会重新查询。

## 在首页快速排查

- 点击首页的「从云端导入」进入云账号列表。右上角暂停图标用于暂时停止监控轮询，再点播放图标即可恢复。悬停图标可查看说明。
- 环形图表示各项数量占全部服务器的比例。每个类别独立计算，存在重叠。
- 点击「到期提醒」筛出已过期和 30 天内到期的服务器。这是列表筛选，关闭窗口后不会弹出桌面通知。
- 「待检查」包括监控项缺失、到期同步报错或已绑定的探针未上报。刚开始同步时数据尚未返回也会计入。点击行可查看采样时间和权限建议。
- 「云监控可用」表示至少一个指标由云厂商返回，可以与「待检查」重叠。按「全部服务器」清除筛选。
- 按 Ctrl+F 搜索名称、地域、系统、实例或备注。可按到期日、名称、CPU、内存或磁盘使用率排序。以 GiB 返回的用量不与百分比混排。勾选「仅无数据」可以只看完全没有采样的机器，小窗口里从厂商下拉框勾选。
- 默认窗口按行数自动设置间距，缩小后可在固定表头下滚动。详情、云账号和探针配置会在窄窗口中上下排列。更改备注和名称不会重新拉取全部服务器。

## 监控读取权限

保留已有的实例和地域查询权限。以下权限按产品添加，账号只需要查询权限，无需开关机或修改配置权限。

| 产品 | 监控权限 | 读取方式 |
| --- | --- | --- |
| 阿里云 ECS | cms:DescribeMetricLast | [云监控](https://help.aliyun.com/zh/cms/cloudmonitor-1-0/developer-reference/api-cms-2019-01-01-describemetriclast)，内存、磁盘可能依赖云助手或云监控插件 |
| 阿里云轻量 | swas-open:DescribeMonitorData | [轻量监控](https://help.aliyun.com/zh/simple-application-server/developer-reference/api-swas-open-2020-06-01-describemonitordata/)，内存和磁盘显示已用 GiB |
| 腾讯云 CVM、轻量 | monitor:GetMonitorData | [云监控](https://cloud.tencent.com/document/api/248/31014)，分别采用 [CVM](https://cloud.tencent.com/document/product/248/6843) 和 [轻量](https://cloud.tencent.com/document/product/248/60127) 的指标与单位 |
| 雨云 RCS | rcs:monitor:read | 在 [密钥管理](https://app.rainyun.com/account/settings/api-key) 保留 rcs:read，额外允许读取监控。支持新版 Bearer 和旧版 X-API-Key |

- 运行期间每 5 分钟轮询云监控，到期时间和开关机状态每 6 小时同步，后者出错时约 15 分钟后重试。手动到期日不被自动导入覆盖。绑定账号和实例后，手填日期也能查监控。剩余天数按北京时间日历日计算。
- CPU、内存、磁盘、入站、出站独立选择来源。带时间戳的云端采样超过 10 分钟、接口失败或指标为空时，使用 55 秒内的探针数据。有效的 0 会保留。雨云使用当前用量接口，显示接收时间。该接口未说明 RCS 网速单位，网速由探针补充。
- 云端网络指公网，探针为网卡汇总。云端磁盘有多个分区时可能显示最高利用率，探针显示合计使用率。两种口径有差异。云端显示运行中不能证明系统或应用可用。
- 手动刷新也会产生 API 调用，额度与计费以厂商为准。右上角可在本次运行中暂停云监控，到期日同步继续执行。

## 需要补充指标时

1. 点击服务器行，选「为这台服务器配置探针」。如果全部指标都可用，可以跳过。
2. 填写被监控服务器能访问到的桌面电脑地址，建议使用私网地址。127.0.0.1 只能监控本机。远程上报需主动勾选允许远程连接，限制防火墙来源。可选上报服务使用 HTTPS，默认端口 17864，仅接收探针上报。旧版已启用的接收设置会沿用。
3. 选择目标和操作系统，保存专属 ZIP 到台账所在目录。在 30 分钟内将整包传到指定服务器并解压，保持桌面窗口运行。Windows x64 双击 SkydeckAgent.exe，Linux x64 在解压目录执行 `chmod +x skydeck-agent && ./skydeck-agent`。探针每 15 秒上报一次，需要保持进程运行。
4. 每台机器单独配对。请保护配对包和 agent.json。原先已完成绑定的探针在地址、证书和数据文件不变时会继续工作。

## 从源码构建

项目使用 Rust 2024，0.6.0 在 Rust 1.97.1 上测试。Windows 桌面需要支持 OpenGL 的显卡驱动。界面读取本机 Noto Sans SC 和 Segoe UI 字体，缺少中文首选字体时回退到微软雅黑等系统字体。字体文件未打包，无需联网加载。

在 Windows x64 和 Linux x64 上分别运行以下命令编译对应平台的探针。

```sh
cargo build --release --locked --no-default-features --bin agent
```

在 Windows 项目根目录新建 `bundle` 文件夹，将 Windows 的 `target/release/agent.exe` 和 Linux 的 `target/release/agent` 分别复制为 `bundle/agent.exe`、`bundle/agent-linux`。然后在 PowerShell 中运行以下命令。

```powershell
$env:SKYDECK_BUNDLE = (Resolve-Path .\bundle).Path
cargo test --release --locked --bin skydeck
cargo build --release --locked --bin skydeck
```

生成的 `target/release/skydeck.exe` 内置两种探针。未设置 `SKYDECK_BUNDLE` 时也可以运行上述测试和构建，配对包相关测试会跳过。云接口测试使用离线样本，无需真实密钥。

## 许可证

本项目采用 [MIT License](LICENSE)。第三方依赖遵循各自的许可证。
