# 使用统计（前台窗口采样 + CSV）技术方案

> 状态：草案 v2，未实现
> 目标版本：0.2.0
> 关联：`README.md`、`src-tauri/src/main.rs`、`src-tauri/Cargo.toml`、`src-tauri/capabilities/default.json`

## 1. 目标与非目标

### 目标

- 程序运行期间，按可配置的间隔定时采样**前台窗口**：窗口标题、进程名、PID、exe 路径
- 采样结果按天写入 CSV 文件（`window_logs/YYYY-MM-DD.csv`），与截图目录风格一致，全本地、便携
- 新增左侧菜单「使用统计」页面：按日 / 周 / 月统计各应用使用时长、占比、时间线、热力图、趋势
- 数据源只有 CSV：统计查询时直接解析 CSV 聚合，不新增数据库表
- 记录计时器**跟随截屏开关**：点「开始定时截图」后开始记录，点「停止截图」后停止

### 非目标

- 不做空闲检测（不调 `GetLastInputInfo`），键鼠无操作期间照常计时
- 不统计后台/被遮挡窗口（只采前台窗口）
- 不使用 OCR 做应用识别（OCR 只服务于原有的截图搜索功能）
- 不引入 ML 模型，不联网，不新增系统权限

### 与 v1 方案的差异

| | v1（基于截图） | v2（本方案） |
|---|---|---|
| 数据来源 | 已有截图 + OCR 文本 | Win32 API 定时采样前台窗口 |
| 应用识别 | 标题栏 OCR / 关键词规则，准确率 70~90% | 进程名 + 窗口标题，接近 100% |
| 存储 | SQLite `usage_shots` 等 5 张表 | 按天 CSV 文件，无新表 |
| 采样频率 | 受截屏间隔限制 | 独立配置 `window_log_interval_secs`，可低至 1 秒 |
| 历史数据 | 可回填旧截图 | 只能从开启记录后累计 |
| 截图联动 | 核心卖点 | 降级为后续可选增强（按时间段匹配截图文件名） |

## 2. 数据采集

### 2.1 Win32 API 调用链

每次采样（目标耗时 < 1 ms，仅在进程名取不到时触发第 2 级枚举）：

```
GetForegroundWindow()                         → HWND（可能为空：锁屏/桌面切换瞬间）
  ├─ GetWindowThreadProcessId(hwnd)           → PID
  │    ├─【第 1 级】OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
  │    │      └─ QueryFullProcessImageNameW() → exe 完整路径
  │    │      └─ CloseHandle()
  │    ├─【第 2 级】失败时：CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)
  │    │      └─ Process32FirstW / Process32NextW 按 PID 匹配 → szExeFile（仅文件名）
  │    └─【第 3 级】仍失败：process、exe_path 留空，只记录标题，靠标题规则兜底（见 2.2）
  ├─ GetWindowTextLengthW / GetWindowTextW    → 窗口标题（不依赖 OpenProcess，始终尝试）
```

- `process` 取 exe 路径的文件名（如 `Code.exe`），`exe_path` 保留完整路径；第 2 级拿不到路径，`exe_path` 为空
- `windows` crate 需新增的 features（以 `windows = "0.61"` 为准，编译时核对）：
  - `Win32_UI_WindowsAndMessaging`（`GetForegroundWindow`、`GetWindowTextW`、`GetWindowThreadProcessId`）
  - `Win32_System_Threading`（`OpenProcess`、`QueryFullProcessImageNameW`、`PROCESS_QUERY_LIMITED_INFORMATION`）
  - `Win32_System_Diagnostics_ToolHelp`（`CreateToolhelp32Snapshot`、`Process32FirstW`、`Process32NextW`）
  - `Win32_Foundation`（`HWND`、`CloseHandle` 等基础类型）
- 新增模块 `src-tauri/src/foreground.rs`，对外只暴露一个函数：

```rust
pub struct ForegroundInfo {
    pub pid: u32,
    pub process: String,    // exe 文件名，取不到时为空
    pub exe_path: String,   // 完整路径，取不到时为空
    pub title: String,      // 窗口标题，可能为空
}

/// 采样一次前台窗口。任何一步失败都尽量降级返回部分信息，不 panic、不阻塞。
pub fn sample_foreground() -> Option<ForegroundInfo>
```

**进程名降级链**

1. `OpenProcess` + `QueryFullProcessImageNameW`：普通桌面程序，拿到完整路径
2. 失败时用 `CreateToolhelp32Snapshot` 按 PID 查进程名：不打开目标进程句柄，**受保护进程、反作弊进程、提权进程都在系统进程列表里**（任务管理器同款来源），不需要任何权限；只在第 1 级失败时调用，并在内存里做 PID → 进程名 的短缓存（如 5 分钟或进程切换时失效），避免每拍枚举
3. 仍失败（进程已退出、PID 被复用等）：`process` 留空，只记录窗口标题，交给标题规则兜底

### 2.2 边界情况处理

| 情况 | 处理 |
|---|---|
| 前台窗口属于管理员权限进程，非提权的我们 `OpenProcess` 失败（`ACCESS_DENIED`） | 走第 2 级 Toolhelp32 快照拿 exe 文件名；仍拿不到则 `process`、`exe_path` 留空，仍用 `GetWindowTextW` 拿标题，统计时归「未知」，可在规则里按标题关键词归类 |
| 游戏 / 带内核反作弊的程序（Vanguard、EAC、BattlEye 等）拦截外部进程句柄 | 同上：`OpenProcess` 失败 → 第 2 级快照查进程名（受保护进程也会出现在进程列表里）→ 失败则只靠窗口标题规则兜底；`GetWindowTextW` 读标题不依赖 `OpenProcess` |
| UWP 应用前台进程是 `ApplicationFrameHost.exe` | 用 `EnumChildWindows` / `FindWindowEx` 找同属该框架但 PID 不同的子窗口，取子窗口的 PID 与标题作为真实应用；找不到则照常记 `ApplicationFrameHost.exe` |
| `GetForegroundWindow` 返回空（锁屏、UAC 弹窗瞬间、切换桌面） | 本次采样写一行 `process`/`title` 均为空的记录（保持"每次采样一行"的连续性），统计时归「未知」 |
| 标题为空（无标题窗口） | 正常记录，`title` 为空字符串 |
| 标题含逗号、引号、换行 | CSV 转义处理（见 2.4） |
| `OpenProcess` 成功但进程已退出 | 读取失败按"取不到"处理，走第 2 级快照；仍失败返回空字符串 |

> 降级原则：进程名拿不到不等于放弃这一拍——标题照样写入 CSV，统计端用标题规则尽力归类，最后才落到「未知」。

### 2.3 采样计时器

- 独立 tokio 任务，与截屏循环互不阻塞；采样本身 < 1 ms
- **生命周期跟随截屏开关**：
  - `start_capture_loop` 成功启动时同时启动窗口记录任务
  - `stop_capture` 时同时停止（复用 `wait_cancellable` 风格的 200ms 取消检查，或独立 `AtomicBool`）
  - 「启动时自动开始记录」（`auto_start_capture`）走的也是 `start_capture_loop`，所以开机自启场景自动生效
  - 手动单次截图（`take_screenshot`）**不**启动计时器
- 采样间隔读设置 `window_log_interval_secs`（后端 clamp 到 `1..=3600`），**每个 tick 读一次**（存在 `AtomicU64` 里），设置改动下一拍生效，不用重启计时器
- 时序：启动后立刻采一次，然后按 `tokio::time::sleep(interval)` 循环；每拍用 `Local::now()` 重新取时间
- 系统睡眠唤醒 / 时钟回拨造成的长间隔或乱序：采集时照常写入，统计时按 3.2 的规则截断

### 2.4 CSV 文件

**目录与命名**

```
<exe 所在目录>/
├─ window_logs/
│  ├─ 2026-12-19.csv
│  └─ 2026-12-20.csv
```

- 与 `screenshots/` 平级，程序目录下；首次写入时创建目录
- 每天一个文件，按 `Local::now()` 的日期切换；跨零点后第一拍自动新建下一天文件
- `.gitignore` 增加 `window_logs/`

**格式**：每次采样一行（不论窗口是否变化），首行表头，UTF-8 带 BOM（Excel 直接打开中文不乱码）

```csv
time,pid,process,exe_path,window_title
14:30:25.412,12345,Code.exe,C:\Program Files\Microsoft VS Code\Code.exe,"main.rs - screen-snapshot - Visual Studio Code"
14:30:30.415,12345,Code.exe,C:\Program Files\Microsoft VS Code\Code.exe,"main.rs - screen-snapshot - Visual Studio Code"
14:30:35.418,6789,msedge.exe,C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe,"使用统计方案 - 个人笔记 - Microsoft Edge"
14:30:40.420,3456,,,原神
```

| 列 | 类型 | 说明 |
|---|---|---|
| `time` | `HH:MM:SS.mmm` | 本地时间，毫秒精度；日期由文件名给出 |
| `pid` | 数字或空 | 进程 PID |
| `process` | 字符串或空 | exe 文件名（如 `Code.exe`），取不到为空 |
| `exe_path` | 字符串或空 | 完整路径，第 2/3 级降级时为空 |
| `window_title` | 字符串或空 | 窗口标题，换行符替换为空格后再写入，保证一行一条 |

**写入规则**

- 转义：字段含 `,`、`"`、`\r`、`\n` 时用双引号包裹，内部 `"` 翻倍为 `""`（写一个 10 行的 `csv_escape` 辅助函数，不引入新 crate）
- 写文件用追加模式（`OpenOptions::new().create(true).append(true)`），打开后写入一行并 flush
- 文件不存在时先写 `\u{FEFF}time,pid,process,exe_path,window_title\n` 再写数据行
- 若用户用 Excel 打开当天的 CSV 导致追加失败：不中断计时器，跳过本次写入并在内存里记一次错误（前端「使用统计」页可提示"日志文件被占用"），下一拍重试
- 每次采样一行，不做去重/合并（按约定）
- 数据量：5 秒间隔约 1.7 万行/天（约 2 MB/天），1 秒间隔约 8.6 万行/天（约 10 MB/天）；不做自动清理（与截图一致）

## 3. 统计聚合（直接解析 CSV）

### 3.1 解析与缓存

- 查询某个日期范围时，列出 `window_logs/` 下对应日期的 CSV 文件并解析
- 内存缓存：`Mutex<HashMap<String, DayCache>>`，键为日期，缓存 `(mtime, size, Vec<Sample>)`；文件 mtime/size 变了才重新解析
  - 历史日期文件不再变化，命中缓存后查询为 O(行数) 聚合
  - 当天的文件持续追加，每次查询重新解析当天文件（1.7 万行解析约几毫秒）
- 解析失败的行（列数不对、时间格式错）跳过，不中断整天；空文件/无文件返回空结果
- 读取时用 `BufReader` 逐行解析，去掉首行 BOM 和表头；行内时间用 `chrono::NaiveTime::parse_from_str("%H:%M:%S%.3f")`

### 3.2 时长归属

每次采样一行，每行代表一个采样间隔：

```
第 i 行时长 = min(t[i+1] - t[i], cap)
最后一行时长 = min(interval, 当天 24:00 - t_last, now - t_last)   // 取有效上限
cap = window_log_interval_secs * 2   // 容忍偶发掉一拍
```

- 正常 5 秒间隔：每行 5 秒，一天连续记录时长 ≈ 记录时长
- 截屏停止后重新开始、系统睡眠唤醒、时钟回拨：相邻两行间隔远大于 `cap` 或为负 → 只按 `cap` 计（时钟回拨按 0），不把空白算给上一个窗口
- 跨天：每天文件独立计算，最后一行的时长不超过当天 24:00
- 每行归属到 `process`（为空则「未知」）；同一进程的相邻行在时间线里合并成段
- 不统计切换次数（采样间隔会漏掉快速切换，次数既不准也难指导行动）；日视图的对应位置展示**截图数量**，取 `screenshots/<date>/` 下图片文件数

### 3.3 应用名与类别配置（`usage_config.json`）

**代码里不硬编码任何映射**，所有「进程/标题 → 应用名/类别」的对应关系全部由程序目录下的单个配置文件 `<exe 目录>/usage_config.json` 定义（便携、可手改、可整体拷贝迁移）。代码里只有一份「首次启动模板」：文件不存在时把内置的常用规则（119 条）写入该文件，之后完全以文件内容为准，运行时不会绕过配置文件使用内置规则：

```json
{
  "categories": ["工作", "沟通", "开发", "学习", "娱乐", "游戏", "系统", "其他"],
  "rules": [
    {
      "match_process": "WeChat.exe",
      "match_title_contains": "",
      "app_name": "微信",
      "category": "沟通"
    },
    {
      "match_process": "chrome.exe",
      "match_title_contains": "GitHub",
      "app_name": "GitHub",
      "category": "开发"
    },
    {
      "match_process": "",
      "match_title_contains": "原神",
      "app_name": "原神",
      "category": "游戏"
    }
  ]
}
```

**字段说明**

| 字段 | 说明 |
|---|---|
| `categories` | 类别列表，仅用于统计页/规则抽屉的下拉选项，不参与匹配；`其他`、`未知` 为保留类别 |
| `rules[].match_process` | 进程名匹配，**不区分大小写、精确匹配**（如 `Code.exe`）；留空表示不按进程匹配 |
| `rules[].match_title_contains` | 窗口标题关键词，**不区分大小写、子串匹配**；留空表示不按标题匹配 |
| `rules[].app_name` | 命中后显示的应用名 |
| `rules[].category` | 命中后归入的类别，建议取自 `categories` |

**匹配语义**

- 按 `rules` 数组顺序从上到下匹配，**第一条命中的规则生效**
- 两个匹配条件都为空的规则忽略
- 两个条件都非空时为「与」关系：进程名和标题关键词同时满足才命中
- 只填 `match_title_contains` 的规则用于兜底进程名拿不到的场景（游戏、提权程序），或对浏览器等泛进程做细化
- **没有任何规则命中时**：`process` 非空则应用名取 `process` 本身、类别记 `其他`；`process` 为空则应用名与类别都记 `未知`——不查任何硬编码表

**排除列表（`exclude_rules`）**

- 结构：`[{ "match_process": "explorer.exe", "match_title_contains": "" }]`，匹配语义与 `rules` 完全一致（进程名精确、标题子串，两者都填为「与」，两个都空则忽略，任一命中即排除）
- 排除的行 CSV 照常采集写入，但统计时**不计入时长**，也不进入应用排行、类别占比、每日趋势、时间线、热力图与截图匹配
- 内置模板默认排除 `LockApp.exe`（锁屏）与 `explorer.exe`（桌面/资源管理器）；旧配置文件缺少该字段时视为空列表，不自动排除

**首次启动与容错**

- 文件不存在时写入内置默认模板：`categories` 为 `开发 / 浏览器 / 沟通 / 文档办公 / 设计创作 / 影音娱乐 / 游戏 / 系统工具 / 其他`，`rules` 为预置的常用应用进程规则（末尾附少量游戏标题兜底规则）；之后不再自动改写，用户删改后不会被内置规则覆盖
- 规则抽屉的「恢复默认规则」通过 `get_builtin_usage_config` 取回同一份模板填入草稿，点「保存并刷新」后才写回文件
- JSON 解析失败：按空规则处理（全部落到未命中兜底），并在 `get_usage_status().last_error` 里提示"配置文件格式错误"
- 统计查询每次读取该文件，按 mtime 缓存；改完文件或通过规则抽屉保存后，刷新统计页即可生效，无需重算 CSV
- 规则抽屉的新增/删除/保存直接读写这一个文件（整文件读、整文件写），不再有独立的规则表或数据库记录

## 4. 设置项

`settings.json` 新增字段（`Settings` 结构体 + 前端 `settings` store 同步）：

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `window_log_interval_secs` | number | `5` | 窗口采样间隔（秒），后端 clamp 到 1~3600 |

- 设置页新增「使用统计」分区：
  - 「窗口记录间隔」下拉/预设：1 秒、2 秒、5 秒、10 秒、30 秒、1 分钟；说明文字："定时截图运行期间，按此间隔记录当前前台窗口和进程，用于使用统计"
  - 说明"记录随「开始定时截图」启停，不需要单独开关"
- 修改后防抖保存（沿用 `saveDebounced`），后端 `save_settings` 时同步更新内存里的 `AtomicU64`，计时器下一拍生效
- 已有 `settings.json` 缺该字段时由 `#[serde(default)]` 回落默认值

## 5. 后端命令（Tauri）

| 命令 | 参数 | 返回 |
|---|---|---|
| `get_usage_summary` | `range`: `day`/`week`/`month`；`anchor`: `YYYY-MM-DD` | `total_secs`、`days`、`by_app: [{app, process, category, seconds, percent}]`、`by_category`、`by_day: [{date, seconds}]`、`unknown_secs`、`row_count`、`screenshot_count`（`range=day` 时返回 `screenshots/<date>/` 的图片数） |
| `get_usage_timeline` | `date`: `YYYY-MM-DD` | `segments: [{start_ms, end_ms, app, process, title, category}]`（相邻同应用合并） |
| `get_usage_heatmap` | `range`, `anchor` | `7×24` 时长矩阵（星期 × 小时） |
| `get_usage_shots` | `range`, `anchor`, `app?` | 范围内（或指定应用的）截图，附带按时间匹配到的 `process` / `title` / `app` / `category` |
| `get_usage_config` / `save_usage_config` | 整份配置对象 | 配置对象 / 空 |
| `get_usage_status` | — | `{ recording: bool, interval_secs: u64, log_dir: String, last_error: Option<String> }` |

- 日期参数复用 `is_valid_date_dir` 校验（v1 已实现），拒绝 `../` 与不存在的日期
- 周范围按周一到周日（`chrono::NaiveDate` 的 `weekday().num_days_from_monday()`）；月范围按自然月
- 无 CSV 的日期返回空统计，不报错

## 6. 前端页面

### 6.1 导航

- `Sidebar.vue` 新增「使用统计」入口（柱状图 SVG 图标），路由 `/usage`
- 路由懒加载 `views/Usage.vue`
- `App.vue` 用 `<keep-alive>`，页面需用 `onActivated` 刷新（参考 `History.vue` 现有写法）

### 6.2 页面结构

1. **工具栏**：`日 / 周 / 月` 分段切换 + 日期导航 `‹ 2026-12-19 ›` +「今天」按钮 + 右侧「刷新」
2. **状态提示条**：`get_usage_status().recording === false` 时显示"定时截图未运行，窗口记录已暂停；请先在控制台开始定时截图"，不隐藏已有历史统计
3. **概览卡片**（4 个）：
   - 日视图：记录总时长、**截图数量**、最常用应用、未识别占比
   - 周/月视图：记录总时长、日均时长、最常用应用、未识别占比
4. **应用排行**：横向条形图（div 宽度百分比 + transition），每行：应用名、类别色点、时长、占比；点击行展开该应用的进程名与窗口标题明细
5. **类别占比**：堆叠横条或 SVG 环形图
6. **时间线（日视图）**：0~24 点彩色甘特条，悬停显示应用/标题/起止时间，相邻同应用合并
7. **热力图（周/月视图）**：星期 × 小时矩阵，颜色深浅表示累计时长
8. **趋势**：近 7 / 30 天每日总时长柱状图

### 6.3 规则管理

- 页面右上角「规则」按钮打开弹窗，分 3 个 Tab：类别 / 规则列表 / 排除列表
- 规则 Tab：应用名、进程名匹配、标题关键词匹配、类别下拉；支持新增、删除、调整顺序；保存即整份写回 `usage_config.json`，关闭弹窗后自动刷新统计
- 「恢复默认规则」：把内置模板（`UsageConfig::builtin()`，含 119 条规则与 2 条默认排除项）填入草稿，保存后生效
- 排除列表 Tab：可增删排除项（进程名 / 标题包含），保存后立即按新排除列表重算统计

### 6.4 图表实现

不引图表库，保持零 UI 框架取向：条形图用 `div` 宽度，环形图/时间线/热力图/趋势用 SVG，配色沿用 Tailwind `slate` + `primary` 色板，类别固定颜色映射。

## 7. 实现分期

### Phase 1：采集与存储（约半天）

- `foreground.rs`：Win32 采样封装（OpenProcess 主路径 + Toolhelp32 快照降级 + 标题采集）+ 边界降级
- `Cargo.toml` 加 features
- `usage.rs`：采样计时器（跟随 `start_capture_loop` / `stop_capture` 启停）、CSV 写入与转义、按天切文件
- `settings`：`window_log_interval_secs` 字段与内存同步
- 设置页「使用统计」分区
- `.gitignore` 加 `window_logs/`

### Phase 2：统计后端（约半天）

- CSV 解析 + 内存缓存（mtime/size 失效）
- 时长归属与聚合、`get_usage_summary`、`get_usage_timeline`、`get_usage_status`
- `usage_config.json` 读写与命令（首次启动写入内置默认规则模板；另有 `get_builtin_usage_config` 供「恢复默认规则」使用）

### Phase 3：统计页面（约半天）

- `/usage` 路由、侧栏入口、`Usage.vue`
- 日/周/月切换、概览卡片、应用排行、类别占比、规则管理抽屉
- 暂停状态提示条

### Phase 4：增强（可选）

- 时间线甘特图、热力图、趋势图
- 按时间段匹配截图文件名，查看当时截屏（复用灯箱）
- CSV 导出/清理策略、按标题关键词做站点/项目归类

## 8. 风险与注意点

- **CSV 被 Excel 占用**：追加打开失败时跳过本拍并记录错误，不中断计时器；页面提示"日志文件被占用，可能影响统计完整性"
- **权限差异 / 反作弊游戏**：管理员窗口、带内核反作弊的游戏 `OpenProcess` 会被拒；靠 Toolhelp32 快照拿进程名，再不行用标题规则兜底，剩余体现在「未知」占比上
- **时钟变化**：负差值按 0、超长间隔按 `cap` 截断；跨天按日期文件隔离
- **跟随截屏开关**：用户若习惯不点「开始定时截图」，就不会有数据；页面状态条要明确提示
- **便携目录不可写**：与现有 `settings.json` / `screenshots/` 相同的假设，启动失败已有 `startup-error.log` 机制
- **隐私**：窗口标题可能包含文档名、聊天对象名、网页标题，CSV 为明文；全部本地不联网，设置页说明这一点
- **CSV 体积**：1 秒间隔约 10 MB/天，不做自动清理，与截图保留策略一致（后续可加）
- **配置文件缺失/损坏**：`usage_config.json` 缺失时写入内置默认规则模板（之后以文件为准）；损坏时按空规则运行并在状态里报错，统计仍可用（只是没有应用名/类别映射）

## 9. 待确认问题

1. `window_logs/` 目录名和 CSV 列名是否满意（`time,pid,process,exe_path,window_title`）
2. 采样间隔默认 5 秒是否合适
3. 时间线、热力图、趋势放在 Phase 4，还是 Phase 3 一起做
4. 是否需要「窗口记录暂停」临时开关（比如演示/录屏时不想记录）
5. ~~首次启动的空 `usage_config.json` 模板是否需要放示例规则~~ → 已改为首次启动写入内置常用规则，规则抽屉可一键恢复默认
