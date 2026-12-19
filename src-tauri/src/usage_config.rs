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

use crate::usage_defaults;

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
    /// 排除列表：命中后不计入时间、也不出现在任何统计里（CSV 仍照常记录）
    pub exclude_rules: Vec<ExcludeRule>,
}

impl Default for UsageConfig {
    fn default() -> Self {
        Self {
            categories: vec![OTHER_CATEGORY.to_string()],
            rules: Vec::new(),
            exclude_rules: Vec::new(),
        }
    }
}

impl UsageConfig {
    /// 内置的初始规则模板：首次启动写入 `usage_config.json`，之后可在规则抽屉里随意增删改。
    /// 只是「文件不存在时的初始内容」，运行时不会绕过配置文件直接使用它。
    pub fn builtin() -> Self {
        Self {
            categories: usage_defaults::DEFAULT_CATEGORIES
                .iter()
                .map(|c| c.to_string())
                .collect(),
            rules: usage_defaults::DEFAULT_RULES
                .iter()
                .map(|&(process, title, app, category)| UsageRule {
                    match_process: process.to_string(),
                    match_title_contains: title.to_string(),
                    app_name: app.to_string(),
                    category: category.to_string(),
                })
                .collect(),
            exclude_rules: usage_defaults::DEFAULT_EXCLUDE_RULES
                .iter()
                .map(|&(process, title)| ExcludeRule {
                    match_process: process.to_string(),
                    match_title_contains: title.to_string(),
                })
                .collect(),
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

/// 排除项：匹配条件与 `UsageRule` 相同（进程名精确、标题子串，两者都填为「与」），
/// 命中后该行不计入时长、不出现在排行/类别/时间线/热力图/截图匹配里。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ExcludeRule {
    pub match_process: String,
    pub match_title_contains: String,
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

/// 单个匹配条件判定：两个条件都非空时为「与」关系；都为空时恒不命中。
fn conditions_match(rule_process: &str, rule_title: &str, proc_lc: &str, title_lc: &str) -> bool {
    let p = rule_process.trim().to_lowercase();
    let t = rule_title.trim().to_lowercase();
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
}

/// 按规则匹配：按数组顺序，第一条命中的生效。
/// 两个条件都非空时为「与」关系；都为空则忽略该规则。
pub fn match_rule<'a>(config: &'a UsageConfig, process: &str, title: &str) -> Option<&'a UsageRule> {
    let proc_lc = process.trim().to_lowercase();
    let title_lc = title.to_lowercase();

    config
        .rules
        .iter()
        .find(|rule| conditions_match(&rule.match_process, &rule.match_title_contains, &proc_lc, &title_lc))
}

/// 是否命中排除列表（任一排除项满足条件即排除）。
pub fn is_excluded(config: &UsageConfig, process: &str, title: &str) -> bool {
    let proc_lc = process.trim().to_lowercase();
    let title_lc = title.to_lowercase();
    config
        .exclude_rules
        .iter()
        .any(|rule| conditions_match(&rule.match_process, &rule.match_title_contains, &proc_lc, &title_lc))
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

    let mut exclude_rules: Vec<ExcludeRule> = Vec::new();
    for mut rule in config.exclude_rules.drain(..) {
        rule.match_process = rule.match_process.trim().to_string();
        rule.match_title_contains = rule.match_title_contains.trim().to_string();
        if rule.match_process.is_empty() && rule.match_title_contains.is_empty() {
            continue; // 两个匹配条件都为空的排除项忽略
        }
        let duplicate = exclude_rules.iter().any(|e| {
            e.match_process.eq_ignore_ascii_case(&rule.match_process)
                && e.match_title_contains.to_lowercase() == rule.match_title_contains.to_lowercase()
        });
        if !duplicate {
            exclude_rules.push(rule);
        }
    }

    Ok(UsageConfig {
        categories,
        rules,
        exclude_rules,
    })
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
            exclude_rules: Vec::new(),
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
            exclude_rules: Vec::new(),
        };
        store.save(&custom).unwrap();
        let (loaded, err) = store.load();
        assert!(err.is_none());
        assert_eq!(loaded, custom);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exclude_rules_match_like_rules_and_ignore_empty() {
        let mut c = cfg(vec![]);
        c.exclude_rules = vec![
            ExcludeRule { match_process: "LockApp.exe".into(), match_title_contains: "".into() },
            ExcludeRule { match_process: "".into(), match_title_contains: "广告".into() },
            ExcludeRule { match_process: "chrome.exe".into(), match_title_contains: "工作台".into() },
            ExcludeRule { match_process: "  ".into(), match_title_contains: " ".into() },
        ];
        // 进程名精确、不区分大小写
        assert!(is_excluded(&c, "lockapp.exe", "任何标题"));
        assert!(is_excluded(&c, "LockApp.exe", ""));
        // 仅标题子串
        assert!(is_excluded(&c, "unknown.exe", "这是一个广告窗口"));
        // 两个条件为「与」
        assert!(is_excluded(&c, "chrome.exe", "我的工作台 - Chrome"));
        assert!(!is_excluded(&c, "chrome.exe", "其他页面"));
        assert!(!is_excluded(&c, "Code.exe", "main.rs"));
        // 空条件项不生效
        let n = normalize(c).unwrap();
        assert_eq!(n.exclude_rules.len(), 3);
        assert!(!is_excluded(&n, "", "随便什么"));
    }

    #[test]
    fn exclude_field_missing_defaults_to_empty_and_builtin_has_defaults() {
        // 旧配置文件缺 exclude_rules 字段：视为空列表，不排除任何程序
        let old: UsageConfig = serde_json::from_str(r#"{"categories":["其他"],"rules":[]}"#).unwrap();
        assert!(old.exclude_rules.is_empty());

        // 内置模板默认排除 LockApp.exe 与 explorer.exe
        let b = UsageConfig::builtin();
        assert!(is_excluded(&b, "LockApp.exe", "Windows 默认锁屏界面"));
        assert!(is_excluded(&b, "EXPLORER.EXE", "Program Manager"));
        assert!(!is_excluded(&b, "Code.exe", "main.rs"));
        // 内置配置规范化后保持原样（排除项已去空白、去重）
        assert_eq!(normalize(b.clone()).unwrap(), b);
    }
}
