//! 설정 파일 (`%APPDATA%\BellSnap\config\config.toml`).
//! 처음 실행하면 설명이 달린 기본 파일을 만들어 둔다.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::history;
use crate::output::{self, CopyMode};

const DEFAULT_FILE: &str = r#"# BellSnap 설정
# 고친 뒤 메인 창 또는 트레이 메뉴의 "설정 다시 불러오기"를 누르면 바로 적용됩니다.

# 실행 모드.
#   "standalone" : 앱을 실행할 때에만 작동하고, 창을 닫으면 완전히 종료
#   "tray"       : 창을 닫으면 시스템 트레이에 상주하며 전역 단축키와 트레이 아이콘으로 작동
run_mode = "standalone"

# 캡쳐를 저장할 폴더. 비워 두면 사진\Captures 폴더에 저장합니다.
# 경로는 작은따옴표로 감싸세요. 예: save_dir = 'D:\캡쳐'
save_dir = ''

# 캡쳐 직후 클립보드에 올릴 것.
#   "image" : 이미지 (채팅 창 등에 바로 붙여넣기)
#   "path"  : 저장된 파일의 경로 (터미널 에이전트에 붙여넣기)
#   "none"  : 올리지 않음
copy = "image"

# 캡쳐할 때 효과음을 낼지 (true / false).
sound = true

# 히스토리 창에 보여 줄 최근 캡쳐 개수 (1~100).
history_size = 20

# 히스토리 창에서 캡쳐 목록을 둘 자리.
#   "right" : 오른쪽에 세로로 (큰 미리보기는 왼쪽)
#   "top"   : 위쪽에 가로로 (큰 미리보기는 아래)
history_layout = "right"

# 기억해 둘 복사한 텍스트 개수 (1~100). 프로그램을 끄면 사라집니다.
text_history_size = 30

# 전역 단축키. Ctrl, Alt, Shift, Win 과 글자·숫자·F1~F12 를 + 로 잇습니다.
# 비워 두면 그 단축키는 쓰지 않습니다.
[hotkeys]
region = "Ctrl+Alt+A"        # 영역 캡쳐
again = "Ctrl+Alt+S"         # 같은 영역 다시 캡쳐
history = "Ctrl+Alt+D"       # 캡쳐 히스토리 (편집기)
region_edit = "Ctrl+Alt+E"   # 영역 캡쳐 후 바로 편집기 열기
text_history = "Ctrl+Alt+Q"  # 복사한 텍스트 히스토리
lab_summary = "Ctrl+Alt+L"   # 클립보드 EMR Lab. 요약
"#;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub run_mode: RunMode,
    /// 이전 버전 설정 파일 호환용 (사용하지 않음).
    #[serde(default, rename = "standalone_action")]
    _legacy_standalone_action: Option<String>,
    save_dir: String,
    pub copy: CopyMode,
    pub sound: bool,
    pub history_size: usize,
    pub history_layout: HistoryLayout,
    pub text_history_size: usize,
    pub hotkeys: Hotkeys,
}

/// 앱 실행 모드.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    /// 시스템 트레이에 상주한다.
    Tray,
    /// 앱을 실행할 때에만 작동하고 작업이 끝나면 종료한다.
    #[serde(alias = "once", alias = "ondemand", alias = "app")]
    Standalone,
}

impl RunMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunMode::Tray => "tray",
            RunMode::Standalone => "standalone",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "tray" => Some(Self::Tray),
            "standalone" | "once" | "ondemand" | "app" => Some(Self::Standalone),
            _ => None,
        }
    }
}

/// 히스토리 창에서 캡쳐 목록이 놓이는 자리.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryLayout {
    Right,
    Top,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    pub region: String,
    pub again: String,
    pub history: String,
    pub region_edit: String,
    pub text_history: String,
    pub lab_summary: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            run_mode: RunMode::Standalone,
            _legacy_standalone_action: None,
            save_dir: String::new(),
            copy: CopyMode::Image,
            sound: true,
            history_size: 20,
            history_layout: HistoryLayout::Right,
            text_history_size: 30,
            hotkeys: Hotkeys::default(),
        }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            region: "Ctrl+Alt+A".into(),
            again: "Ctrl+Alt+S".into(),
            history: "Ctrl+Alt+D".into(),
            region_edit: "Ctrl+Alt+E".into(),
            text_history: "Ctrl+Alt+Q".into(),
            lab_summary: "Ctrl+Alt+L".into(),
        }
    }
}

impl Config {
    /// 설정 파일을 읽는다. 파일이 없으면 기본 파일을 만들고 기본값을 돌려준다.
    pub fn load() -> Result<Self> {
        let path = path()?;
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, DEFAULT_FILE)
                .with_context(|| format!("설정 파일을 만들지 못했습니다: {}", path.display()))?;
        }
        let text = fs::read_to_string(&path)
            .with_context(|| format!("설정 파일을 읽지 못했습니다: {}", path.display()))?;
        Self::parse(&text).with_context(|| format!("설정 파일에 오류가 있습니다: {}", path.display()))
    }

    fn parse(text: &str) -> Result<Self> {
        let config: Config = toml::from_str(text)?;
        if !(1..=history::MAX_ENTRIES).contains(&config.history_size) {
            bail!("history_size 는 1~{} 사이여야 합니다", history::MAX_ENTRIES);
        }
        if !(1..=100).contains(&config.text_history_size) {
            bail!("text_history_size 는 1~100 사이여야 합니다");
        }
        Ok(config)
    }

    /// 캡쳐를 저장할 폴더.
    pub fn save_dir(&self) -> Result<PathBuf> {
        match self.save_dir.trim() {
            "" => output::default_dir(),
            dir => Ok(PathBuf::from(dir)),
        }
    }
}

/// 설정 파일의 `run_mode` 값만 갱신한다. 파일이 없으면 기본 파일을 만든 뒤 바꾼다.
pub fn save_run_mode(mode: RunMode) -> Result<()> {
    let path = path()?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, DEFAULT_FILE)
            .with_context(|| format!("설정 파일을 만들지 못했습니다: {}", path.display()))?;
    }
    let text = fs::read_to_string(&path)
        .with_context(|| format!("설정 파일을 읽지 못했습니다: {}", path.display()))?;
    let updated = update_run_mode_text(&text, mode);
    fs::write(&path, updated)
        .with_context(|| format!("설정 파일을 저장하지 못했습니다: {}", path.display()))
}

/// TOML 원문에서 첫 `[section]` 앞의 `run_mode` 값을 바꾸거나, 없으면 추가한다.
fn update_run_mode_text(text: &str, mode: RunMode) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new_assignment = format!("run_mode = \"{}\"", mode.as_str());
    let mut lines: Vec<String> = text.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();

    let first_section = lines
        .iter()
        .position(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with('[') && !trimmed.starts_with('#')
        })
        .unwrap_or(lines.len());

    let existing = lines[..first_section].iter().position(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            return false;
        }
        let Some((key, _)) = trimmed.split_once('=') else {
            return false;
        };
        key.trim() == "run_mode"
    });

    if let Some(idx) = existing {
        let old = &lines[idx];
        let indent_len = old.len() - old.trim_start().len();
        let indent = &old[..indent_len];
        let comment = find_inline_comment(old);
        lines[idx] = match comment {
            Some(c) => format!("{indent}{new_assignment}{c}"),
            None => format!("{indent}{new_assignment}"),
        };
    } else if first_section < lines.len() {
        lines.insert(first_section, String::new());
        lines.insert(first_section, new_assignment);
    } else {
        if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(new_assignment);
        } else if let Some(last) = lines.last_mut() {
            *last = new_assignment;
            lines.push(String::new());
        } else {
            lines.push(new_assignment);
        }
    }

    lines.join(newline)
}

/// 문자열 리터럴 밖의 `# ...` 인라인 주석(앞 공백 포함)을 찾아 돌려준다.
fn find_inline_comment(line: &str) -> Option<&str> {
    let mut in_double = false;
    let mut in_single = false;
    let mut escape = false;
    for (i, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => {
                    let start = line[..i].trim_end().len();
                    return Some(&line[start..]);
                }
                _ => {}
            }
        }
    }
    None
}

/// 설정 파일의 위치.
pub fn path() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "BellSnap")
        .context("설정 폴더를 찾지 못했습니다")?;
    Ok(dirs.config_dir().join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_matches_defaults() {
        assert_eq!(Config::parse(DEFAULT_FILE).unwrap(), Config::default());
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn overrides_are_read() {
        let config = Config::parse(
            "save_dir = 'D:\\캡쳐'\ncopy = \"path\"\nhistory_size = 5\n[hotkeys]\nagain = \"\"\n",
        )
        .unwrap();
        assert_eq!(config.save_dir().unwrap(), PathBuf::from("D:\\캡쳐"));
        assert_eq!(config.copy, CopyMode::Path);
        assert_eq!(config.history_size, 5);
        assert_eq!(config.hotkeys.again, "");
        assert_eq!(config.hotkeys.region, "Ctrl+Alt+A");
    }

    #[test]
    fn bad_values_are_rejected() {
        assert!(Config::parse("copy = \"jpg\"").is_err());
        assert!(Config::parse("sound = \"on\"").is_err());
        assert!(!Config::parse("sound = false").unwrap().sound);
        assert!(Config::parse("history_size = 0").is_err());
        assert!(Config::parse("history_size = 101").is_err());
        assert!(Config::parse("text_history_size = 0").is_err());
        assert!(Config::parse("history_layout = \"left\"").is_err());
        assert_eq!(
            Config::parse("history_layout = \"top\"").unwrap().history_layout,
            HistoryLayout::Top
        );
        assert!(Config::parse("hotkey = 1").is_err()); // 오타 난 항목 이름
    }

    #[test]
    fn run_mode_parses_and_accepts_legacy_field() {
        assert_eq!(Config::default().run_mode, RunMode::Standalone);

        assert_eq!(Config::parse("run_mode = \"standalone\"").unwrap().run_mode, RunMode::Standalone);
        assert_eq!(Config::parse("run_mode = \"once\"").unwrap().run_mode, RunMode::Standalone);
        assert_eq!(Config::parse("run_mode = \"tray\"").unwrap().run_mode, RunMode::Tray);
        assert_eq!(
            Config::parse("run_mode = \"tray\"\nstandalone_action = \"history\"\n")
                .unwrap()
                .run_mode,
            RunMode::Tray
        );
        assert!(Config::parse("run_mode = \"invalid\"").is_err());
        assert_eq!(RunMode::parse("ondemand"), Some(RunMode::Standalone));
        assert_eq!(RunMode::parse("TRAY"), Some(RunMode::Tray));
        assert_eq!(RunMode::parse("nope"), None);
    }

    #[test]
    fn update_run_mode_replaces_in_default_file() {
        let updated = update_run_mode_text(DEFAULT_FILE, RunMode::Standalone);
        let parsed = Config::parse(&updated).unwrap();
        assert_eq!(parsed.run_mode, RunMode::Standalone);
        assert_eq!(parsed.hotkeys, Hotkeys::default());

        let back = update_run_mode_text(&updated, RunMode::Tray);
        assert_eq!(Config::parse(&back).unwrap().run_mode, RunMode::Tray);
    }

    #[test]
    fn update_run_mode_inserts_before_first_section_for_legacy_file() {
        let legacy = "sound = false\n[hotkeys]\nregion = \"Ctrl+Alt+A\"\n";
        let updated = update_run_mode_text(legacy, RunMode::Standalone);
        let parsed = Config::parse(&updated).unwrap();
        assert_eq!(parsed.run_mode, RunMode::Standalone);
        assert!(!parsed.sound);
        assert_eq!(parsed.hotkeys.region, "Ctrl+Alt+A");

        // Preserves inline comment when updating existing assignment.
        let with_comment = "run_mode = \"tray\" # 모드\n[hotkeys]\n";
        let updated_comment = update_run_mode_text(with_comment, RunMode::Standalone);
        assert!(updated_comment.contains("run_mode = \"standalone\" # 모드"));
        assert_eq!(Config::parse(&updated_comment).unwrap().run_mode, RunMode::Standalone);
    }
}
