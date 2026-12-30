# Android Release 构建与手动验收清单

适用于 issue #28：Android 10+（API 29+）release APK 侧载分发。

## 1. 构建 release APK

前置条件：`ANDROID_HOME`（或 `ANDROID_SDK_ROOT`）指向 Android SDK，JDK 17+；`android/app/src/main/jniLibs` 中已包含 Rust 核心库（需要重新编译时先运行 `android/scripts/build-rust.sh`）。

```bash
cd android
./gradlew.bat :app:assembleRelease
```

产物：`android/app/build/outputs/apk/release/app-release.apk`。

### 签名配置

release 签名从环境变量或本地 `android/keystore.properties` 读取，**密钥与密码不提交到仓库**（`android/.gitignore` 已忽略 `keystore.properties`、`*.jks`、`*.keystore`）。

环境变量：

- `PULSEMUSE_KEYSTORE_FILE`：keystore 文件路径
- `PULSEMUSE_KEYSTORE_PASSWORD`：keystore 密码
- `PULSEMUSE_KEY_ALIAS`：密钥别名
- `PULSEMUSE_KEY_PASSWORD`：密钥密码

或创建 `android/keystore.properties`：

```properties
storeFile=/absolute/path/to/pulsemuse-release.jks
storePassword=...
keyAlias=pulsemuse
keyPassword=...
```

生成自己的发布密钥示例（密钥文件放在仓库外）：

```bash
keytool -genkeypair -keystore ~/pulsemuse-release.jks -alias pulsemuse \
  -keyalg RSA -keysize 2048 -validity 10000
```

未提供任何签名配置时，release 构建直接失败并提示缺失项，不再回退到 debug 签名；只提供部分签名配置时同样直接失败。

验证签名：

```bash
$ANDROID_HOME/build-tools/36.0.0/apksigner verify --verbose --print-certs \
  android/app/build/outputs/apk/release/app-release.apk
```

## 2. 权限与前台服务类型

| 声明 | 用途 |
| --- | --- |
| `BLUETOOTH` / `BLUETOOTH_ADMIN`（maxSdk 30） | Android 10–11 蓝牙扫描与连接 |
| `ACCESS_FINE_LOCATION`（maxSdk 30） | Android 10–11 BLE 扫描定位要求 |
| `BLUETOOTH_SCAN`（`neverForLocation`） / `BLUETOOTH_CONNECT` | Android 12+ 蓝牙扫描与连接 |
| `POST_NOTIFICATIONS` | Android 13+ 前台服务通知 |
| `INTERNET` | 模型供应商、WebDAV 同步 |
| `RECORD_AUDIO` | 系统音频播放捕获（声音共鸣） |
| `FOREGROUND_SERVICE` | 设备控制前台服务 |
| `FOREGROUND_SERVICE_CONNECTED_DEVICE` | `connectedDevice` 前台服务类型（BLE 控制） |
| `FOREGROUND_SERVICE_MEDIA_PROJECTION` | `mediaProjection` 前台服务类型（声音共鸣） |

`DeviceControlService` 声明为 `android:exported="false"`，`android:foregroundServiceType="connectedDevice|mediaProjection"`。声音共鸣开启时请求 `RECORD_AUDIO` 与 `MediaProjection` 授权（系统音频播放捕获，不使用麦克风），随后以 `mediaProjection` 类型启动前台服务。应用声明 `networkSecurityConfig` 禁止 Java/WebView 栈明文 HTTP；Rust 侧请求另由 `validate_transport_url` 强制仅回环允许 `http://`。

## 3. 本地已验证项

验证日期：2026-12-29。

| 检查项 | 命令 | 结果 |
| --- | --- | --- |
| release APK 构建 | `./gradlew.bat :app:assembleRelease` | 通过，生成 `app-release.apk`（62.5 MB） |
| APK 已签名且可安装 | `apksigner verify --verbose --print-certs app-release.apk` | 通过（v2 签名；必须配置发布密钥，未配置时构建直接失败） |
| 权限与前台服务类型 | `aapt2 dump badging app-release.apk` + `ManifestPermissionsTest` | 通过，权限齐全，`connectedDevice\|mediaProjection` |
| 单元测试 | `./gradlew.bat :app:testDebugUnitTest` | 通过 |

## 4. 手动验收清单（Android 10+ 真机）

在 Android 10（API 29）及以上真机侧载 `app-release.apk` 后逐项执行，并在“结果”列记录通过/失败与备注。

| # | 验收项 | 步骤 | 预期 | 结果 |
| --- | --- | --- | --- | --- |
| 1 | 安装与启动 | `adb install -r app-release.apk`，启动应用 | 安装成功；三个底部页签“控制 / AI / 设置”可切换，无崩溃 | 待真机验收 |
| 2 | 权限申请 | 首次进入“控制”页，授予蓝牙/定位（按系统版本）与通知权限 | 权限说明卡片出现；授权后显示扫描与连接控件 | 待真机验收 |
| 3 | 设备控制 | 扫描并连接 TF-ROCK；调节强度、停止、加热、播放/停止波形 | 设备按操作震动；电量/状态/波形进度实时更新；停止后立即停止 | 待真机验收 |
| 4 | 前台服务 | 连接并开始控制后切到后台/锁屏 | 通知栏显示“PulseMuse 设备控制”常驻通知与“停止”按钮；锁屏后控制保持；点“停止”停止设备并更新通知 | 待真机验收 |
| 5 | AI 对话 | 在“设置 → 模型配置”填写供应商与模型；在“AI”新建会话、发送消息、重新生成 | 流式回复正常；工具调用可控制设备；会话可切换/重命名/删除 | 待真机验收 |
| 6 | 记忆表 | 在“AI → 记忆表”查看表与行；执行“立即整理”、编辑行、切换注入模式 | 记忆表加载与刷新正常；整理后内容更新；编辑保存成功 | 待真机验收 |
| 7 | 设备状态栏 | 在 AI 页查看迷你设备状态栏并展开完整状态栏 | 迷你/完整状态栏显示当前强度、模式、倒计时与记忆表信息；展开/收起正常 | 待真机验收 |
| 8 | 声音共鸣 | 连接设备后点“开启声音共鸣”，依次授予录音与屏幕/系统音频采集授权，播放音乐并调节敏感度 | 音量与震动随系统播放音频变化；拒绝授权时提示“未授权系统音频采集”且不启用麦克风；关闭后停止采集 | 待真机验收 |
| 9 | WebDAV 同步 | 在“设置 → WebDAV 同步”填写 URL/用户名/应用密码，测试连接，保存同步密码与同步项，点“立即同步” | 连接测试成功；同步完成并显示状态；两端会话记录/人设/世界书/主角卡/模型配置按勾选项同步；错误密码有明确报错 | 待真机验收 |
| 10 | 升级安装 | 使用同一发布密钥重新构建并 `adb install -r` 覆盖安装 | 覆盖安装成功，本地数据保留 | 待真机验收 |

### 真机验收记录

| 日期 | 设备型号 | Android 版本 | APK 版本/签名 | 结果 | 备注 |
| --- | --- | --- | --- | --- | --- |
| 待填写 | | | | | |
