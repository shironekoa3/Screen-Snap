//! 使用统计的应用规则配置（`usage_config.json`）。
//!
//! 代码里**不内置任何映射**：所有「进程/标题 → 应用名/类别」的对应关系
//! 全部来自程序目录下的单个配置文件。首次启动（文件不存在）时把内置的
//! 常用规则写成初始模板，之后完全以文件为准；规则抽屉里也可以一键恢复默认。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

pub const CONFIG_FILE_NAME: &str = "usage_config.json";
/// 保留类别：没有规则命中且进程名为空时归入
pub const UNKNOWN_CATEGORY: &str = "未知";
/// 默认类别：没有规则命中但有进程名时归入
pub const OTHER_CATEGORY: &str = "其他";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UsageConfig {
    /// 类别列表，仅用于前端下拉选项，不参与匹配
    pub categories: Vec<String>,
    pub rules: Vec<UsageRule>,
}

impl Default for UsageConfig {
    fn default() -> Self {
        Self {
            categories: vec![OTHER_CATEGORY.to_string()],
            rules: Vec::new(),
        }
    }
}

impl UsageConfig {
    /// 内置的初始规则模板：首次启动写入 `usage_config.json`，之后可在规则抽屉里随意增删改。
    /// 只是「文件不存在时的初始内容」，运行时不会绕过配置文件直接使用它。
    pub fn builtin() -> Self {
        let mut rules: Vec<UsageRule> = Vec::new();
        let mut add = |process: &str, title: &str, app: &str, category: &str| {
            rules.push(UsageRule {
                match_process: process.to_string(),
                match_title_contains: title.to_string(),
                app_name: app.to_string(),
                category: category.to_string(),
            });
        };

        // 开发
        add("Code.exe", "", "Visual Studio Code", "开发");
        add("Cursor.exe", "", "Cursor", "开发");
        add("Trae.exe", "", "Trae", "开发");
        add("idea64.exe", "", "IntelliJ IDEA", "开发");
        add("pycharm64.exe", "", "PyCharm", "开发");
        add("webstorm64.exe", "", "WebStorm", "开发");
        add("goland64.exe", "", "GoLand", "开发");
        add("rider64.exe", "", "Rider", "开发");
        add("studio64.exe", "", "Android Studio", "开发");
        add("devenv.exe", "", "Visual Studio", "开发");
        add("WindowsTerminal.exe", "", "Windows Terminal", "开发");
        add("pwsh.exe", "", "PowerShell", "开发");
        add("powershell.exe", "", "Windows PowerShell", "开发");
        add("cmd.exe", "", "命令提示符", "开发");
        add("git-bash.exe", "", "Git Bash", "开发");
        add("sublime_text.exe", "", "Sublime Text", "开发");
        add("notepad++.exe", "", "Notepad++", "开发");
        add("HBuilderX.exe", "", "HBuilderX", "开发");
        add("WeChatDevTools.exe", "", "微信开发者工具", "开发");
        add("Postman.exe", "", "Postman", "开发");
        add("Apifox.exe", "", "Apifox", "开发");
        add("dbeaver.exe", "", "DBeaver", "开发");
        add("navicat.exe", "", "Navicat", "开发");
        add("Docker Desktop.exe", "", "Docker Desktop", "开发");

        // 浏览器
        add("chrome.exe", "", "Google Chrome", "浏览器");
        add("msedge.exe", "", "Microsoft Edge", "浏览器");
        add("firefox.exe", "", "Firefox", "浏览器");
        add("360se.exe", "", "360 安全浏览器", "浏览器");
        add("360chrome.exe", "", "360 极速浏览器", "浏览器");
        add("QQBrowser.exe", "", "QQ 浏览器", "浏览器");
        add("SogouExplorer.exe", "", "搜狗浏览器", "浏览器");
        add("opera.exe", "", "Opera", "浏览器");
        add("brave.exe", "", "Brave", "浏览器");

        // 沟通
        add("WeChat.exe", "", "微信", "沟通");
        add("Weixin.exe", "", "微信", "沟通");
        add("QQ.exe", "", "QQ", "沟通");
        add("TIM.exe", "", "TIM", "沟通");
        add("DingTalk.exe", "", "钉钉", "沟通");
        add("Feishu.exe", "", "飞书", "沟通");
        add("Lark.exe", "", "飞书", "沟通");
        add("WXWork.exe", "", "企业微信", "沟通");
        add("WeCom.exe", "", "企业微信", "沟通");
        add("Telegram.exe", "", "Telegram", "沟通");
        add("Discord.exe", "", "Discord", "沟通");
        add("Slack.exe", "", "Slack", "沟通");
        add("ms-teams.exe", "", "Microsoft Teams", "沟通");
        add("Teams.exe", "", "Microsoft Teams", "沟通");
        add("Zoom.exe", "", "Zoom", "沟通");

        // 文档办公
        add("WINWORD.EXE", "", "Word", "文档办公");
        add("EXCEL.EXE", "", "Excel", "文档办公");
        add("POWERPNT.EXE", "", "PowerPoint", "文档办公");
        add("OUTLOOK.EXE", "", "Outlook", "文档办公");
        add("ONENOTE.EXE", "", "OneNote", "文档办公");
        add("wps.exe", "", "WPS 文字", "文档办公");
        add("et.exe", "", "WPS 表格", "文档办公");
        add("wpp.exe", "", "WPS 演示", "文档办公");
        add("wpspdf.exe", "", "WPS PDF", "文档办公");
        add("Acrobat.exe", "", "Adobe Acrobat", "文档办公");
        add("AcroRd32.exe", "", "Adobe Reader", "文档办公");
        add("Notion.exe", "", "Notion", "文档办公");
        add("Obsidian.exe", "", "Obsidian", "文档办公");
        add("Typora.exe", "", "Typora", "文档办公");
        add("XMind.exe", "", "XMind", "文档办公");
        add("YoudaoNote.exe", "", "有道云笔记", "文档办公");

        // 设计创作
        add("Photoshop.exe", "", "Adobe Photoshop", "设计创作");
        add("Illustrator.exe", "", "Adobe Illustrator", "设计创作");
        add("AfterFX.exe", "", "Adobe After Effects", "设计创作");
        add("Premiere Pro.exe", "", "Adobe Premiere Pro", "设计创作");
        add("Figma.exe", "", "Figma", "设计创作");
        add("blender.exe", "", "Blender", "设计创作");
        add("acad.exe", "", "AutoCAD", "设计创作");
        add("sai.exe", "", "PaintTool SAI", "设计创作");
        add("krita.exe", "", "Krita", "设计创作");
        add("JianyingPro.exe", "", "剪映专业版", "设计创作");
        add("mspaint.exe", "", "画图", "设计创作");

        // 影音娱乐
        add("cloudmusic.exe", "", "网易云音乐", "影音娱乐");
        add("QQMusic.exe", "", "QQ 音乐", "影音娱乐");
        add("KuGou.exe", "", "酷狗音乐", "影音娱乐");
        add("Spotify.exe", "", "Spotify", "影音娱乐");
        add("PotPlayerMini64.exe", "", "PotPlayer", "影音娱乐");
        add("PotPlayerMini.exe", "", "PotPlayer", "影音娱乐");
        add("vlc.exe", "", "VLC", "影音娱乐");
        add("Douyin.exe", "", "抖音", "影音娱乐");

        // 游戏
        add("Steam.exe", "", "Steam", "游戏");
        add("EpicGamesLauncher.exe", "", "Epic Games", "游戏");
        add("WeGame.exe", "", "WeGame", "游戏");
        add("Battle.net.exe", "", "Battle.net", "游戏");
        add("EAapp.exe", "", "EA App", "游戏");
        add("upc.exe", "", "Ubisoft Connect", "游戏");
        add("GenshinImpact.exe", "", "原神", "游戏");
        add("YuanShen.exe", "", "原神", "游戏");
        add("StarRail.exe", "", "崩坏：星穹铁道", "游戏");
        add("ZenlessZoneZero.exe", "", "绝区零", "游戏");
        add("LeagueClient.exe", "", "英雄联盟", "游戏");
        add("League of Legends.exe", "", "英雄联盟", "游戏");
        add("cs2.exe", "", "Counter-Strike 2", "游戏");
        add("dota2.exe", "", "Dota 2", "游戏");
        add("VALORANT-Win64-Shipping.exe", "", "无畏契约", "游戏");
        add("GTA5.exe", "", "GTA V", "游戏");
        add("Cyberpunk2077.exe", "", "赛博朋克 2077", "游戏");
        add("b1-Win64-Shipping.exe", "", "黑神话：悟空", "游戏");

        // 系统工具
        add("explorer.exe", "", "文件资源管理器", "系统工具");
        add("notepad.exe", "", "记事本", "系统工具");
        add("CalculatorApp.exe", "", "计算器", "系统工具");
        add("Taskmgr.exe", "", "任务管理器", "系统工具");
        add("SystemSettings.exe", "", "设置", "系统工具");
        add("Everything.exe", "", "Everything", "系统工具");
        add("Bandizip.exe", "", "Bandizip", "系统工具");
        add("7zFM.exe", "", "7-Zip", "系统工具");
        add("WinRAR.exe", "", "WinRAR", "系统工具");
        add("Snipaste.exe", "", "Snipaste", "系统工具");
        add("PowerToys.exe", "", "PowerToys", "系统工具");
        add("regedit.exe", "", "注册表编辑器", "系统工具");

        // 标题兜底：进程名拿不到或不在上面列表里的游戏，按窗口标题归类
        add("", "原神", "原神", "游戏");
        add("", "崩坏：星穹铁道", "崩坏：星穹铁道", "游戏");
        add("", "绝区零", "绝区零", "游戏");
        add("", "英雄联盟", "英雄联盟", "游戏");
        add("", "黑神话：悟空", "黑神话：悟空", "游戏");
        add("", "无畏契约", "无畏契约", "游戏");

        Self {
            categories: vec![
                "开发".into(),
                "浏览器".into(),
                "沟通".into(),
                "文档办公".into(),
                "设计创作".into(),
                "影音娱乐".into(),
                "游戏".into(),
                "系统工具".into(),
                OTHER_CATEGORY.into(),
            ],
            rules,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct UsageRule {
    /// 进程名精确匹配（不区分大小写），留空表示不按进程匹配
    pub match_process: String,
    /// 窗口标题子串匹配（不区分大小写），留空表示不按标题匹配
    pub match_title_contains: String,
    pub app_name: String,
    pub category: String,
}

/// 一条记录映射后的结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub app: String,
    pub category: String,
}

pub fn config_path(app_dir: &Path) -> PathBuf {
    app_dir.join(CONFIG_FILE_NAME)
}

/// 按规则匹配：按数组顺序，第一条命中的生效。
/// 两个条件都非空时为「与」关系；都为空则忽略该规则。
pub fn match_rule<'a>(config: &'a UsageConfig, process: &str, title: &str) -> Option<&'a UsageRule> {
    let proc_lc = process.trim().to_lowercase();
    let title_lc = title.to_lowercase();

    config.rules.iter().find(|rule| {
        let p = rule.match_process.trim().to_lowercase();
        let t = rule.match_title_contains.trim().to_lowercase();
        if p.is_empty() && t.is_empty() {
            return false;
        }
        if !p.is_empty() && p != proc_lc {
            return false;
        }
        if !t.is_empty() && !title_lc.contains(&t) {
            return false;
        }
        true
    })
}

/// 把一行的进程名 + 窗口标题解析成应用名与类别。
/// 没有规则命中时：有进程名就用进程名本身、类别「其他」；进程名为空则应用「未知」、类别「未知」。
pub fn resolve(config: &UsageConfig, process: &str, title: &str) -> Resolved {
    if let Some(rule) = match_rule(config, process, title) {
        let app = rule.app_name.trim();
        let category = rule.category.trim();
        return Resolved {
            app: if app.is_empty() {
                process.trim().to_string()
            } else {
                app.to_string()
            },
            category: if category.is_empty() {
                OTHER_CATEGORY.to_string()
            } else {
                category.to_string()
            },
        };
    }

    let process = process.trim();
    if process.is_empty() {
        Resolved {
            app: UNKNOWN_CATEGORY.to_string(),
            category: UNKNOWN_CATEGORY.to_string(),
        }
    } else {
        Resolved {
            app: process.to_string(),
            category: OTHER_CATEGORY.to_string(),
        }
    }
}

/// 规范化配置：去空白、去重、丢弃条件全空的规则、校验应用名。
fn normalize(mut config: UsageConfig) -> Result<UsageConfig, String> {
    let mut categories: Vec<String> = Vec::new();
    for c in config.categories.drain(..) {
        let c = c.trim().to_string();
        if c.is_empty() || c == UNKNOWN_CATEGORY || categories.contains(&c) {
            continue;
        }
        categories.push(c);
    }
    if !categories.iter().any(|c| c == OTHER_CATEGORY) {
        categories.push(OTHER_CATEGORY.to_string());
    }

    let mut rules: Vec<UsageRule> = Vec::new();
    for (i, mut rule) in config.rules.drain(..).enumerate() {
        rule.match_process = rule.match_process.trim().to_string();
        rule.match_title_contains = rule.match_title_contains.trim().to_string();
        rule.app_name = rule.app_name.trim().to_string();
        rule.category = rule.category.trim().to_string();
        if rule.match_process.is_empty() && rule.match_title_contains.is_empty() {
            continue; // 两个匹配条件都为空的规则忽略
        }
        if rule.app_name.is_empty() {
            return Err(format!("第 {} 条规则缺少应用显示名", i + 1));
        }
        if rule.category.is_empty() {
            rule.category = OTHER_CATEGORY.to_string();
        }
        rules.push(rule);
    }

    Ok(UsageConfig { categories, rules })
}

struct Cached {
    mtime: Option<SystemTime>,
    len: u64,
    config: UsageConfig,
    error: Option<String>,
}

/// 配置文件的读取缓存：按 mtime + 文件大小失效，手改文件后刷新统计即可生效。
pub struct ConfigStore {
    path: PathBuf,
    cache: Mutex<Option<Cached>>,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            cache: Mutex::new(None),
        }
    }

    /// 读取配置；文件缺失时写入内置默认规则模板，JSON 损坏时按空规则运行并返回错误信息。
    pub fn load(&self) -> (UsageConfig, Option<String>) {
        let meta = match fs::metadata(&self.path) {
            Ok(m) => Some(m),
            Err(_) => {
                // 首次启动（或文件被删）：写入内置默认规则模板
                let template = UsageConfig::builtin();
                if let Err(e) = self.write(&template) {
                    return (template, Some(e));
                }
                fs::metadata(&self.path).ok()
            }
        };

        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);

        if let Ok(guard) = self.cache.lock() {
            if let Some(c) = guard.as_ref() {
                if c.mtime == mtime && c.len == len {
                    return (c.config.clone(), c.error.clone());
                }
            }
        }

        let (config, error) = match fs::read_to_string(&self.path) {
            Ok(content) => match serde_json::from_str::<UsageConfig>(&content) {
                Ok(cfg) => (normalize(cfg).unwrap_or_else(|_| UsageConfig::default()), None),
                Err(e) => (
                    UsageConfig::default(),
                    Some(format!("{} 格式错误: {}", CONFIG_FILE_NAME, e)),
                ),
            },
            Err(e) => (
                UsageConfig::default(),
                Some(format!("读取 {} 失败: {}", CONFIG_FILE_NAME, e)),
            ),
        };

        if let Ok(mut guard) = self.cache.lock() {
            *guard = Some(Cached {
                mtime,
                len,
                config: config.clone(),
                error: error.clone(),
            });
        }
        (config, error)
    }

    /// 保存配置：规范化 → 写文件 → 刷新缓存。
    pub fn save(&self, config: &UsageConfig) -> Result<UsageConfig, String> {
        let normalized = normalize(config.clone())?;
        self.write(&normalized)?;
        let meta = fs::metadata(&self.path).ok();
        if let Ok(mut guard) = self.cache.lock() {
            *guard = Some(Cached {
                mtime: meta.as_ref().and_then(|m| m.modified().ok()),
                len: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                config: normalized.clone(),
                error: None,
            });
        }
        Ok(normalized)
    }

    fn write(&self, config: &UsageConfig) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {}", e))?;
        }
        let mut content = serde_json::to_string_pretty(config)
            .map_err(|e| format!("序列化配置失败: {}", e))?;
        content.push('\n');
        fs::write(&self.path, content).map_err(|e| format!("保存 {} 失败: {}", CONFIG_FILE_NAME, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(rules: Vec<UsageRule>) -> UsageConfig {
        UsageConfig {
            categories: vec!["开发".into(), "沟通".into(), "其他".into()],
            rules,
        }
    }

    fn rule(proc: &str, title: &str, app: &str, cat: &str) -> UsageRule {
        UsageRule {
            match_process: proc.into(),
            match_title_contains: title.into(),
            app_name: app.into(),
            category: cat.into(),
        }
    }

    #[test]
    fn match_process_case_insensitive() {
        let c = cfg(vec![rule("Code.exe", "", "VS Code", "开发")]);
        assert_eq!(resolve(&c, "code.exe", "anything").app, "VS Code");
        assert_eq!(resolve(&c, "Code.exe", "").category, "开发");
        assert_eq!(resolve(&c, "other.exe", "").app, "other.exe");
    }

    #[test]
    fn match_title_and_both_conditions() {
        let c = cfg(vec![
            rule("chrome.exe", "GitHub", "GitHub", "开发"),
            rule("chrome.exe", "", "Chrome", "沟通"),
        ]);
        // 标题 + 进程都满足 → 第一条命中
        assert_eq!(resolve(&c, "chrome.exe", "PR #12 · GitHub").app, "GitHub");
        // 标题不满足 → 落到通用 chrome 规则
        assert_eq!(resolve(&c, "chrome.exe", "Bing").app, "Chrome");
        // 进程不满足 → 两条都不命中
        assert_eq!(resolve(&c, "msedge.exe", "GitHub").app, "msedge.exe");
    }

    #[test]
    fn title_only_rule_fallback_for_missing_process() {
        let c = cfg(vec![rule("", "原神", "原神", "游戏")]);
        let r = resolve(&c, "", "原神");
        assert_eq!(r.app, "原神");
        assert_eq!(r.category, "游戏");
    }

    #[test]
    fn unmatched_fallbacks() {
        let c = cfg(vec![]);
        let with_proc = resolve(&c, "WeChat.exe", "微信");
        assert_eq!(with_proc.app, "WeChat.exe");
        assert_eq!(with_proc.category, "其他");
        let empty = resolve(&c, "", "管理员: Windows PowerShell");
        assert_eq!(empty.app, "未知");
        assert_eq!(empty.category, "未知");
    }

    #[test]
    fn empty_condition_rules_are_ignored() {
        let c = cfg(vec![rule("", "", "坏规则", "其他")]);
        assert_eq!(resolve(&c, "a.exe", "x").app, "a.exe");
    }

    #[test]
    fn normalize_drops_empty_rules_and_requires_app_name() {
        let mut c = cfg(vec![
            rule("  ", "  ", "x", "其他"),
            rule(" a.exe ", " ", " App ", " 开发 "),
        ]);
        c.categories = vec![" 开发 ".into(), "开发".into(), "".into(), "未知".into()];
        let n = normalize(c).unwrap();
        assert_eq!(n.rules.len(), 1);
        assert_eq!(n.rules[0].match_process, "a.exe");
        assert_eq!(n.rules[0].app_name, "App");
        assert_eq!(n.categories, vec!["开发".to_string(), "其他".to_string()]);

        let bad = cfg(vec![rule("a.exe", "", "  ", "开发")]);
        assert!(normalize(bad).is_err());
    }

    #[test]
    fn builtin_config_is_already_normalized() {
        let b = UsageConfig::builtin();
        assert!(!b.rules.is_empty());
        assert!(b.categories.iter().any(|c| c == OTHER_CATEGORY));
        assert!(!b.categories.iter().any(|c| c == UNKNOWN_CATEGORY));
        // 内置规则本身应当已经通过规范化（去空白、无空应用名、无重复类别）
        assert_eq!(normalize(b.clone()).unwrap(), b);
    }

    #[test]
    fn builtin_process_rules_are_unique() {
        let b = UsageConfig::builtin();
        let mut seen = std::collections::HashSet::new();
        for r in &b.rules {
            if !r.match_process.is_empty() {
                let key = r.match_process.to_lowercase();
                assert!(seen.insert(key), "进程规则重复: {}", r.match_process);
            }
            // 内置规则的类别都在类别列表里
            assert!(b.categories.contains(&r.category), "未知类别: {}", r.category);
        }
    }

    #[test]
    fn builtin_resolves_common_apps_and_falls_back() {
        let b = UsageConfig::builtin();
        assert_eq!(resolve(&b, "Code.exe", "main.rs - screen-snapshot").app, "Visual Studio Code");
        assert_eq!(resolve(&b, "CHROME.EXE", "Bing").category, "浏览器");
        assert_eq!(resolve(&b, "Weixin.exe", "微信").app, "微信");
        assert_eq!(resolve(&b, "", "原神").app, "原神");
        // 未收录的进程仍走兜底
        let r = resolve(&b, "unknown.exe", "whatever");
        assert_eq!(r.app, "unknown.exe");
        assert_eq!(r.category, OTHER_CATEGORY);
    }

    #[test]
    fn load_creates_builtin_template_when_missing() {
        let dir = std::env::temp_dir().join(format!(
            "screen-snapshot-usage-config-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store = ConfigStore::new(dir.join(CONFIG_FILE_NAME));

        let (cfg, err) = store.load();
        assert!(err.is_none(), "首次加载不应报错: {:?}", err);
        assert_eq!(cfg, UsageConfig::builtin());
        assert!(dir.join(CONFIG_FILE_NAME).exists());

        // 之后的加载从文件读，用户改过的内容不会被内置规则覆盖
        let custom = UsageConfig {
            categories: vec!["开发".into(), OTHER_CATEGORY.into()],
            rules: vec![rule("a.exe", "", "App", "开发")],
        };
        store.save(&custom).unwrap();
        let (loaded, err) = store.load();
        assert!(err.is_none());
        assert_eq!(loaded, custom);

        let _ = fs::remove_dir_all(&dir);
    }
}
