//! BellSnap 단일 GUI 실행 파일 (`BellSnap.exe`).
//! 실행하면 메인 GUI 창이 열리며, 설정 또는 버튼으로 시스템 트레이에 상주하거나 최소화할 수 있다.
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use image::RgbaImage;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::monitor::MonitorHandle;
use winit::window::WindowId;

use chalkak::annotate::Font;
use chalkak::config::{self, Config, RunMode};
use chalkak::flash::Flash;
use chalkak::history::{self, ThumbCache};
use chalkak::history_window::{HistoryOutcome, HistoryWindow};
use chalkak::main_window::{MainOutcome, MainWindow, MainWindowState};
use chalkak::output::{self, CopyMode};
use chalkak::overlay::{self, Canvas, Outcome, Overlay};
use chalkak::pin::PinWindow;
use chalkak::text_history::{self, TextHistory};
use chalkak::text_history_window::{TextHistoryWindow, TextOutcome};
use chalkak::{autostart, capture, capture_canvas, crop_from_canvas, icon, lab, ocr, sound, state};

const APP_NAME: &str = "BellSnap";
const SINGLE_INSTANCE_MUTEX: &str = "Local\\BellSnap_single_instance";
const SHOW_MAIN_EVENT: &str = "Local\\BellSnap_show_main_event";

/// 메뉴나 메인 창이 닫히는 애니메이션이 캡쳐에 찍히지 않도록 기다리는 시간.
const MENU_CLOSE_DELAY: Duration = Duration::from_millis(250);
const WINDOW_HIDE_DELAY: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    ShowMain,
    Region,
    RegionEdit,
    Again,
    Full,
    LabSummary,
    History,
    TextHistory,
    OpenFolder,
    OpenConfig,
    ReloadConfig,
    ToggleTrayMode,
    Autostart,
    Quit,
}

impl Action {
    const ALL: [Action; 14] = [
        Action::ShowMain,
        Action::Region,
        Action::RegionEdit,
        Action::Again,
        Action::Full,
        Action::LabSummary,
        Action::History,
        Action::TextHistory,
        Action::OpenFolder,
        Action::OpenConfig,
        Action::ReloadConfig,
        Action::ToggleTrayMode,
        Action::Autostart,
        Action::Quit,
    ];

    fn id(self) -> &'static str {
        match self {
            Action::ShowMain => "show_main",
            Action::Region => "region",
            Action::RegionEdit => "region_edit",
            Action::Again => "again",
            Action::Full => "full",
            Action::LabSummary => "lab_summary",
            Action::History => "history",
            Action::TextHistory => "text_history",
            Action::OpenFolder => "open_folder",
            Action::OpenConfig => "open_config",
            Action::ReloadConfig => "reload_config",
            Action::ToggleTrayMode => "toggle_tray_mode",
            Action::Autostart => "autostart",
            Action::Quit => "quit",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    fn text(self) -> &'static str {
        match self {
            Action::ShowMain => "메인 창 열기",
            Action::Region => "영역 캡쳐",
            Action::RegionEdit => "영역 캡쳐 후 편집",
            Action::Again => "같은 영역 다시 캡쳐",
            Action::Full => "주 모니터 전체 캡쳐",
            Action::LabSummary => "Lab. 요약",
            Action::History => "캡쳐 히스토리",
            Action::TextHistory => "복사한 텍스트 히스토리",
            Action::OpenFolder => "저장 폴더 열기",
            Action::OpenConfig => "설정 파일 열기",
            Action::ReloadConfig => "설정 다시 불러오기",
            Action::ToggleTrayMode => "시스템 트레이에 상주",
            Action::Autostart => "Windows 시작 시 자동 실행",
            Action::Quit => "종료",
        }
    }

    fn hotkey_text(self, config: &Config) -> Option<&str> {
        let text = match self {
            Action::Region => &config.hotkeys.region,
            Action::RegionEdit => &config.hotkeys.region_edit,
            Action::Again => &config.hotkeys.again,
            Action::LabSummary => &config.hotkeys.lab_summary,
            Action::History => &config.hotkeys.history,
            Action::TextHistory => &config.hotkeys.text_history,
            _ => return None,
        };
        Some(text.trim()).filter(|t| !t.is_empty())
    }

    fn label(self, config: &Config) -> String {
        match self.hotkey_text(config) {
            Some(keys) => format!("{}\t{keys}", self.text()),
            None => self.text().to_string(),
        }
    }

    fn captures_screen(self) -> bool {
        matches!(self, Action::Region | Action::RegionEdit | Action::Again | Action::Full)
    }
}

#[derive(Debug)]
enum AppEvent {
    /// 메인 GUI 창을 열거나 앞으로 가져온다.
    ShowMain,
    /// 단축키: 바로 실행.
    Run(Action),
    /// 트레이 메뉴에서 고름: 메뉴가 닫힌 뒤 실행.
    RunFromMenu(Action),
    /// 클립보드 내용이 바뀌었다.
    ClipboardChanged,
}

type HotkeyTable = Arc<Mutex<Vec<(u32, Action)>>>;

fn main() {
    chalkak::make_dpi_aware();
    if let Err(e) = run() {
        show_error(&format!("{e:#}"));
    }
}

fn run() -> Result<()> {
    let from_autostart = std::env::args().skip(1).any(|a| a == "--autostart");

    let config = Config::load().unwrap_or_else(|e| {
        show_error(&format!("{e:#}\n\n기본 설정으로 실행합니다."));
        Config::default()
    });

    // Windows 로그인 자동 실행인데 단독 모드라면 조용히 종료한다.
    if from_autostart && config.run_mode == RunMode::Standalone {
        return Ok(());
    }

    // 이미 실행 중이면 기존 인스턴스의 메인 창을 깨우고 종료한다.
    let instance_mutex = match try_acquire_single_instance() {
        Some(handle) => handle,
        None => {
            if !from_autostart {
                signal_show_main();
            }
            return Ok(());
        }
    };

    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .context("이벤트 루프를 만들지 못했습니다")?;

    let wakeup_event = spawn_show_main_listener(event_loop.create_proxy());

    let hotkey_table: HotkeyTable = Arc::default();
    let proxy = event_loop.create_proxy();
    let table = hotkey_table.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state != HotKeyState::Pressed {
            return;
        }
        let action = table
            .lock()
            .ok()
            .and_then(|t| t.iter().find(|(id, _)| *id == event.id).map(|(_, a)| *a));
        if let Some(action) = action {
            let _ = proxy.send_event(AppEvent::Run(action));
        }
    }));

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(action) = Action::from_id(event.id.0.as_str()) {
            let _ = proxy.send_event(AppEvent::RunFromMenu(action));
        }
    }));

    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = proxy.send_event(AppEvent::ShowMain);
        }
    }));

    let texts = TextHistory::new(config.text_history_size);
    let proxy = event_loop.create_proxy();

    let mut app = App {
        config,
        from_autostart,
        instance_mutex: Some(instance_mutex),
        wakeup_event,
        hotkey_manager: None,
        hotkey_table,
        registered: Vec::new(),
        tray: None,
        tray_mode_item: None,
        autostart_item: None,
        proxy,
        clipboard_active: Arc::new(AtomicBool::new(false)),
        watcher_spawned: false,
        main_window: None,
        return_to_main: false,
        last_capture_name: None,
        last_status: None,
        pending_action: None,
        selecting: None,
        edit_after_capture: false,
        flash: None,
        pins: Vec::new(),
        history: None,
        thumbs: ThumbCache::default(),
        font: None,
        texts,
        text_window: None,
        paste_target: 0,
    };
    event_loop.run_app(&mut app).context("이벤트 루프 오류")
}

struct App {
    config: Config,
    from_autostart: bool,
    instance_mutex: Option<isize>,
    wakeup_event: Option<isize>,
    hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_table: HotkeyTable,
    registered: Vec<HotKey>,
    tray: Option<TrayIcon>,
    tray_mode_item: Option<CheckMenuItem>,
    autostart_item: Option<CheckMenuItem>,
    proxy: EventLoopProxy<AppEvent>,
    clipboard_active: Arc<AtomicBool>,
    watcher_spawned: bool,
    main_window: Option<MainWindow>,
    /// 메인 창에서 실행한 캡쳐/편집 작업이 끝났을 때 메인 창으로 돌아갈지 여부.
    return_to_main: bool,
    last_capture_name: Option<String>,
    last_status: Option<String>,
    /// 창이 숨겨진 뒤 실행할 예약 작업.
    pending_action: Option<(Instant, Action)>,
    selecting: Option<(Overlay, Canvas)>,
    edit_after_capture: bool,
    flash: Option<Flash>,
    pins: Vec<PinWindow>,
    history: Option<(HistoryWindow, Vec<PathBuf>)>,
    thumbs: ThumbCache,
    font: Option<Rc<Font>>,
    texts: TextHistory,
    text_window: Option<TextHistoryWindow>,
    paste_target: isize,
}

impl Drop for App {
    fn drop(&mut self) {
        self.leave_tray_mode();
        close_handle(self.wakeup_event.take());
        close_handle(self.instance_mutex.take());
    }
}

impl App {
    fn is_subwindow_idle(&self) -> bool {
        self.selecting.is_none()
            && self.history.is_none()
            && self.text_window.is_none()
            && self.flash.is_none()
            && self.pending_action.is_none()
    }

    fn exit_if_not_tray_idle(&self, event_loop: &ActiveEventLoop) {
        if self.tray.is_none()
            && self.main_window.is_none()
            && self.is_subwindow_idle()
            && self.pins.is_empty()
        {
            event_loop.exit();
        }
    }

    fn after_subwindow_closed(&mut self, event_loop: &ActiveEventLoop) {
        if self.return_to_main && self.is_subwindow_idle() {
            self.return_to_main = false;
            if let Err(e) = self.open_main_window(event_loop) {
                show_error(&format!("{e:#}"));
                self.exit_if_not_tray_idle(event_loop);
            }
        } else {
            self.exit_if_not_tray_idle(event_loop);
        }
    }

    fn font(&mut self) -> Result<Rc<Font>> {
        match &self.font {
            Some(font) => Ok(font.clone()),
            None => Ok(self.font.insert(Rc::new(Font::load()?)).clone()),
        }
    }

    fn build_main_state(&self) -> MainWindowState {
        let autostart = autostart::app_exe()
            .and_then(|exe| autostart::is_enabled_for(&exe))
            .unwrap_or(false);
        let status = match (&self.last_status, &self.last_capture_name) {
            (Some(msg), _) => msg.clone(),
            (None, Some(name)) => format!("마지막 캡쳐: {name}"),
            (None, None) => match self.config.save_dir() {
                Ok(dir) => format!("저장 폴더: {}", dir.display()),
                Err(_) => "준비됨".to_string(),
            },
        };
        MainWindowState {
            tray_resident: self.config.run_mode == RunMode::Tray,
            autostart,
            hotkeys: self.config.hotkeys.clone(),
            status,
        }
    }

    fn refresh_main_window(&mut self) {
        if self.main_window.is_some() {
            let state = self.build_main_state();
            if let Some(window) = self.main_window.as_mut() {
                let _ = window.update_state(state);
            }
        }
    }

    fn open_main_window(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        if let Some(window) = &self.main_window {
            window.focus();
            return Ok(());
        }
        let monitor = cursor_monitor(event_loop).context("모니터를 찾지 못했습니다")?;
        let state = self.build_main_state();
        let window = MainWindow::open(
            event_loop,
            (monitor.position(), monitor.size()),
            monitor.scale_factor(),
            state,
        )?;
        self.main_window = Some(window);
        Ok(())
    }

    fn enter_tray_mode(&mut self) -> Result<()> {
        if self.hotkey_manager.is_none() {
            self.hotkey_manager = Some(
                GlobalHotKeyManager::new().context("단축키 관리자를 만들지 못했습니다")?,
            );
        }
        self.apply_hotkeys();

        if self.tray.is_none() {
            let (tray, tray_mode_item, autostart_item) =
                build_tray(&self.config, self.config.run_mode == RunMode::Tray)?;
            self.tray = Some(tray);
            self.tray_mode_item = Some(tray_mode_item);
            self.autostart_item = Some(autostart_item);
        }

        self.clipboard_active.store(true, Ordering::Relaxed);
        if !self.watcher_spawned {
            let proxy = self.proxy.clone();
            let active = self.clipboard_active.clone();
            text_history::spawn_watcher(move || {
                if active.load(Ordering::Relaxed) {
                    let _ = proxy.send_event(AppEvent::ClipboardChanged);
                }
            });
            self.watcher_spawned = true;
            if let Some(text) = text_history::read_clipboard_text() {
                self.texts.push(text);
            }
        }
        Ok(())
    }

    fn leave_tray_mode(&mut self) {
        if let Some(manager) = &self.hotkey_manager {
            for hotkey in self.registered.drain(..) {
                let _ = manager.unregister(hotkey);
            }
        } else {
            self.registered.clear();
        }
        if let Ok(mut shared) = self.hotkey_table.lock() {
            shared.clear();
        }
        self.hotkey_manager = None;
        self.clipboard_active.store(false, Ordering::Relaxed);
        self.tray = None;
        self.tray_mode_item = None;
        self.autostart_item = None;
    }

    fn sync_tray_checks(&self) {
        if let Some(item) = &self.tray_mode_item {
            item.set_checked(self.config.run_mode == RunMode::Tray);
        }
        if let Some(item) = &self.autostart_item {
            let on = autostart::app_exe()
                .and_then(|exe| autostart::is_enabled_for(&exe))
                .unwrap_or(false);
            item.set_checked(on);
        }
    }

    fn toggle_tray_resident(&mut self, from_tray_menu: bool) -> Result<()> {
        let next = match self.config.run_mode {
            RunMode::Tray => RunMode::Standalone,
            RunMode::Standalone => RunMode::Tray,
        };
        config::save_run_mode(next)?;
        self.config.run_mode = next;

        match next {
            RunMode::Tray => {
                self.enter_tray_mode()?;
            }
            RunMode::Standalone => {
                if let Ok(exe) = autostart::app_exe()
                    && autostart::is_enabled_for(&exe).unwrap_or(false)
                {
                    let _ = autostart::disable();
                }
                self.leave_tray_mode();
                if from_tray_menu {
                    show_message(
                        "실행 시에만 작동 모드로 변경했습니다.\n다음부터 창을 닫으면 앱이 완전히 종료됩니다.",
                        false,
                    );
                }
            }
        }
        self.sync_tray_checks();
        self.refresh_main_window();
        Ok(())
    }

    fn toggle_autostart(&mut self) -> Result<()> {
        let exe = autostart::app_exe()?;
        let enable = !autostart::is_enabled_for(&exe)?;
        if enable {
            autostart::enable(&exe)?;
            // 부팅 시 트레이로 자동 시작되도록 상주 모드를 함께 켠다.
            if self.config.run_mode == RunMode::Standalone {
                config::save_run_mode(RunMode::Tray)?;
                self.config.run_mode = RunMode::Tray;
                self.enter_tray_mode()?;
            }
        } else {
            autostart::disable()?;
        }
        self.sync_tray_checks();
        self.refresh_main_window();
        Ok(())
    }

    fn apply_hotkeys(&mut self) {
        let Some(manager) = &self.hotkey_manager else {
            return;
        };
        for hotkey in self.registered.drain(..) {
            let _ = manager.unregister(hotkey);
        }
        let mut table = Vec::new();
        let mut problems = Vec::new();
        for action in Action::ALL {
            let Some(text) = action.hotkey_text(&self.config) else {
                continue;
            };
            let hotkey = match text.parse::<HotKey>() {
                Ok(hotkey) => hotkey,
                Err(_) => {
                    problems.push(format!("{} ({text}): 단축키 표기를 이해하지 못했습니다", action.text()));
                    continue;
                }
            };
            match manager.register(hotkey) {
                Ok(()) => {
                    self.registered.push(hotkey);
                    table.push((hotkey.id(), action));
                }
                Err(_) => problems.push(format!(
                    "{} ({text}): 다른 프로그램이 쓰고 있거나 중복된 단축키입니다",
                    action.text()
                )),
            }
        }
        if let Ok(mut shared) = self.hotkey_table.lock() {
            *shared = table;
        }
        if !problems.is_empty() {
            show_error(&format!(
                "다음 단축키를 등록하지 못했습니다.\n\n{}\n\n메인 창과 트레이 메뉴로는 계속 쓸 수 있습니다.",
                problems.join("\n")
            ));
        }
    }

    fn run_lab_summary(&mut self) -> Result<()> {
        let raw = arboard::Clipboard::new()
            .context("클립보드를 열지 못했습니다")?
            .get_text()
            .context("클립보드에 텍스트가 없습니다.\nEMR 검사결과 표를 먼저 Ctrl+C로 복사해 주세요.")?;
        let summary = lab::summarize(&raw)?;
        output::copy_rich_text(&summary.text, &summary.rtf, &summary.html)?;
        self.last_status = Some(format!(
            "Lab. 요약 완료 ({}개 항목) — 클립보드에 복사됨",
            summary.item_count
        ));
        self.refresh_main_window();
        show_message(
            &format!("Lab. 요약을 클립보드에 복사했습니다.\n\n{}", summary.text),
            false,
        );
        Ok(())
    }

    fn run_from_main(&mut self, event_loop: &ActiveEventLoop, outcome: MainOutcome) {
        let result: Result<()> = match outcome {
            MainOutcome::Region => {
                self.main_window = None;
                self.return_to_main = true;
                self.pending_action = Some((Instant::now() + WINDOW_HIDE_DELAY, Action::Region));
                Ok(())
            }
            MainOutcome::RegionEdit => {
                self.main_window = None;
                self.return_to_main = true;
                self.pending_action = Some((Instant::now() + WINDOW_HIDE_DELAY, Action::RegionEdit));
                Ok(())
            }
            MainOutcome::Again => {
                self.main_window = None;
                self.return_to_main = true;
                self.pending_action = Some((Instant::now() + WINDOW_HIDE_DELAY, Action::Again));
                Ok(())
            }
            MainOutcome::Full => {
                self.main_window = None;
                self.return_to_main = true;
                self.pending_action = Some((Instant::now() + WINDOW_HIDE_DELAY, Action::Full));
                Ok(())
            }
            MainOutcome::LabSummary => self.run_lab_summary(),
            MainOutcome::History => {
                self.main_window = None;
                self.return_to_main = true;
                let res = self.open_history(event_loop);
                if self.history.is_none() {
                    self.after_subwindow_closed(event_loop);
                }
                res
            }
            MainOutcome::TextHistory => {
                self.main_window = None;
                self.return_to_main = true;
                let res = self.open_text_history(event_loop);
                if self.text_window.is_none() {
                    self.after_subwindow_closed(event_loop);
                }
                res
            }
            MainOutcome::OpenFolder => self.config.save_dir().and_then(|dir| {
                std::fs::create_dir_all(&dir)?;
                open_with("explorer.exe", &dir)
            }),
            MainOutcome::OpenConfig => config::path().and_then(|path| open_with("notepad.exe", &path)),
            MainOutcome::ReloadConfig => self.reload_config(event_loop),
            MainOutcome::ToggleTrayResident => self.toggle_tray_resident(false),
            MainOutcome::ToggleAutostart => self.toggle_autostart(),
            MainOutcome::MinimizeToTray => self.enter_tray_mode().map(|()| {
                self.return_to_main = false;
                self.main_window = None;
            }),
            MainOutcome::CloseWindow => {
                if self.config.run_mode == RunMode::Tray {
                    self.enter_tray_mode().map(|()| {
                        self.return_to_main = false;
                        self.main_window = None;
                    })
                } else {
                    self.return_to_main = false;
                    self.main_window = None;
                    self.leave_tray_mode();
                    self.exit_if_not_tray_idle(event_loop);
                    Ok(())
                }
            }
            MainOutcome::Quit => {
                self.quit(event_loop);
                Ok(())
            }
        };
        if let Err(e) = result {
            show_error(&format!("{e:#}"));
            self.after_subwindow_closed(event_loop);
        }
    }

    fn run_action(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        if self.selecting.is_some() && action != Action::Quit {
            return;
        }
        if action == Action::ShowMain {
            if let Err(e) = self.open_main_window(event_loop) {
                show_error(&format!("{e:#}"));
            }
            return;
        }
        if action == Action::TextHistory {
            if self.text_window.take().is_none()
                && let Err(e) = self.open_text_history(event_loop)
            {
                show_error(&format!("{e:#}"));
            }
            self.after_subwindow_closed(event_loop);
            return;
        }
        self.text_window = None;
        if self.history.take().is_some() && action == Action::History {
            self.after_subwindow_closed(event_loop);
            return;
        }
        self.flash = None;
        let result = match action {
            Action::ShowMain => Ok(()),
            Action::Region | Action::RegionEdit => {
                self.edit_after_capture = action == Action::RegionEdit;
                self.start_region(event_loop)
            }
            Action::Again => state::load_last_region().and_then(|rect| {
                let canvas = capture_canvas()?;
                let image = crop_from_canvas(&canvas, rect)?;
                self.finish(&image)?;
                let (x, y) = (rect.x.max(canvas.bounds.x), rect.y.max(canvas.bounds.y));
                self.show_flash(event_loop, x, y, &image)
            }),
            Action::Full => capture::primary_monitor().and_then(|shot| {
                self.finish(&shot.image)?;
                self.show_flash(event_loop, shot.bounds.x, shot.bounds.y, &shot.image)
            }),
            Action::LabSummary => self.run_lab_summary(),
            Action::History => self.open_history(event_loop),
            Action::TextHistory => Ok(()),
            Action::OpenFolder => self.config.save_dir().and_then(|dir| {
                std::fs::create_dir_all(&dir)?;
                open_with("explorer.exe", &dir)
            }),
            Action::OpenConfig => config::path().and_then(|path| open_with("notepad.exe", &path)),
            Action::ReloadConfig => self.reload_config(event_loop),
            Action::ToggleTrayMode => {
                let res = self.toggle_tray_resident(true);
                self.exit_if_not_tray_idle(event_loop);
                res
            }
            Action::Autostart => self.toggle_autostart(),
            Action::Quit => {
                self.quit(event_loop);
                Ok(())
            }
        };
        if let Err(e) = result {
            show_error(&format!("{e:#}"));
            self.after_subwindow_closed(event_loop);
        }
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        self.return_to_main = false;
        self.pending_action = None;
        self.selecting = None;
        self.history = None;
        self.text_window = None;
        self.main_window = None;
        self.flash = None;
        self.pins.clear();
        self.leave_tray_mode();
        event_loop.exit();
    }

    fn reload_config(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        self.config = Config::load()?;
        self.texts.set_limit(self.config.text_history_size);

        if self.config.run_mode == RunMode::Standalone && self.tray.is_some() {
            self.leave_tray_mode();
        } else if self.config.run_mode == RunMode::Tray {
            self.enter_tray_mode()?;
            if let Some(tray) = &self.tray {
                let (menu, tray_mode_item, autostart_item) = build_menu(&self.config, true)?;
                tray.set_menu(Some(Box::new(menu)));
                self.tray_mode_item = Some(tray_mode_item);
                self.autostart_item = Some(autostart_item);
            }
        }
        self.sync_tray_checks();
        self.refresh_main_window();
        self.exit_if_not_tray_idle(event_loop);
        Ok(())
    }

    fn show_flash(&mut self, event_loop: &ActiveEventLoop, x: i32, y: i32, image: &RgbaImage) -> Result<()> {
        self.flash = Some(Flash::show(event_loop, x, y, image)?);
        Ok(())
    }

    fn start_region(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let canvas = capture_canvas()?;
        let overlay = Overlay::open(event_loop, &canvas)?;
        self.selecting = Some((overlay, canvas));
        Ok(())
    }

    fn finish(&mut self, image: &RgbaImage) -> Result<()> {
        let path = output::save_to_dir(image, &self.config.save_dir()?)?;
        output::copy(self.config.copy, image, &path)?;
        if self.config.sound {
            sound::play_capture();
        }
        if let Some(name) = path.file_name() {
            let name_str = name.to_string_lossy().into_owned();
            if let Some(tray) = &self.tray {
                let _ = tray.set_tooltip(Some(format!("{APP_NAME}\n마지막 캡쳐: {name_str}")));
            }
            self.last_capture_name = Some(name_str);
            self.last_status = None;
        }
        self.thumbs.insert(path, image);
        self.refresh_main_window();
        Ok(())
    }

    fn open_text_history(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        if self.texts.items().is_empty() {
            show_message("아직 복사한 텍스트가 없습니다.", false);
            return Ok(());
        }
        self.paste_target = text_history::foreground_window();
        let monitor = cursor_monitor(event_loop).context("모니터를 찾지 못했습니다")?;
        let cursor = overlay::cursor_position().unwrap_or((monitor.position().x, monitor.position().y));
        let font = self.font()?;
        self.text_window = Some(TextHistoryWindow::open(
            event_loop,
            self.texts.items(),
            cursor,
            (monitor.position(), monitor.size()),
            monitor.scale_factor(),
            font,
        )?);
        Ok(())
    }

    fn paste_text(&mut self, index: usize) -> Result<()> {
        let Some(text) = self.texts.items().get(index).cloned() else {
            return Ok(());
        };
        output::copy_text(&text)?;
        self.texts.push(text);
        if !self.return_to_main {
            text_history::paste_into(self.paste_target);
        }
        Ok(())
    }

    fn open_history(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let files = history::recent(&self.config.save_dir()?, self.config.history_size)?;
        self.thumbs.retain(&files);
        let files: Vec<PathBuf> = files
            .into_iter()
            .filter(|path| self.thumbs.get(path).is_ok())
            .collect();
        if files.is_empty() {
            show_message("아직 캡쳐한 것이 없습니다.", false);
            return Ok(());
        }
        let font = self.font()?;
        let entries: Vec<(&Path, &RgbaImage)> = files
            .iter()
            .filter_map(|path| Some((path.as_path(), self.thumbs.cached(path)?)))
            .collect();
        let monitor = cursor_monitor(event_loop).context("모니터를 찾지 못했습니다")?;
        let window = HistoryWindow::open(
            event_loop,
            &entries,
            (monitor.position(), monitor.size()),
            monitor.scale_factor(),
            self.config.history_layout,
            self.config.run_mode == RunMode::Tray,
            font,
        )?;
        self.history = Some((window, files));
        Ok(())
    }

    fn copy_from_history(&mut self, path: &Path, as_path: bool, edited: Option<RgbaImage>) -> Result<()> {
        if let Some(image) = edited {
            let saved = output::save_to_dir(&image, &self.config.save_dir()?)?;
            let mode = if as_path { CopyMode::Path } else { CopyMode::Image };
            output::copy(mode, &image, &saved)?;
            if let Some(name) = saved.file_name() {
                self.last_capture_name = Some(name.to_string_lossy().into_owned());
            }
            self.thumbs.insert(saved, &image);
            self.refresh_main_window();
            return Ok(());
        }
        if as_path {
            return output::copy_path(path);
        }
        let image = image::open(path)
            .with_context(|| format!("이미지를 열지 못했습니다: {}", path.display()))?
            .to_rgba8();
        output::copy(CopyMode::Image, &image, path)
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause == StartCause::Init {
            if self.config.run_mode == RunMode::Tray
                && let Err(e) = self.enter_tray_mode()
            {
                show_error(&format!("{e:#}"));
                event_loop.exit();
                return;
            }
            if !self.from_autostart
                && let Err(e) = self.open_main_window(event_loop)
            {
                show_error(&format!("{e:#}"));
                self.exit_if_not_tray_idle(event_loop);
            }
        }
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::ShowMain => {
                if let Err(e) = self.open_main_window(event_loop) {
                    show_error(&format!("{e:#}"));
                }
            }
            AppEvent::ClipboardChanged => {
                if self.clipboard_active.load(Ordering::Relaxed)
                    && let Some(text) = text_history::read_clipboard_text()
                {
                    self.texts.push(text);
                }
            }
            AppEvent::Run(action) => self.run_action(event_loop, action),
            AppEvent::RunFromMenu(action) => {
                if action.captures_screen() {
                    // 메뉴에서 캡쳐하면 메뉴가 닫힌 뒤 실행하고, 메인 창이 떠 있다면 숨긴다.
                    self.main_window = None;
                    std::thread::sleep(MENU_CLOSE_DELAY);
                }
                self.run_action(event_loop, action);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some((at, action)) = self.pending_action {
            if Instant::now() >= at {
                self.pending_action = None;
                self.run_action(event_loop, action);
                event_loop.set_control_flow(ControlFlow::Wait);
                return;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(at));
            return;
        }
        match &self.flash {
            Some(flash) if Instant::now() < flash.until() => {
                event_loop.set_control_flow(ControlFlow::WaitUntil(flash.until()));
            }
            Some(_) => {
                self.flash = None;
                self.after_subwindow_closed(event_loop);
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            None => {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(window) = self.main_window.as_mut().filter(|w| w.window_id() == id) {
            let outcome = match window.handle(event) {
                Ok(None) => return,
                Ok(Some(outcome)) => outcome,
                Err(e) => {
                    show_error(&format!("{e:#}"));
                    return;
                }
            };
            self.run_from_main(event_loop, outcome);
            return;
        }
        if let Some(index) = self.pins.iter().position(|pin| pin.window_id() == id) {
            match self.pins[index].handle(event) {
                Ok(false) => {}
                Ok(true) => {
                    self.pins.remove(index);
                    self.exit_if_not_tray_idle(event_loop);
                }
                Err(e) => {
                    self.pins.remove(index);
                    show_error(&format!("{e:#}"));
                    self.exit_if_not_tray_idle(event_loop);
                }
            }
            return;
        }
        if let Some(window) = self.text_window.as_mut().filter(|w| w.window_id() == id) {
            let outcome = match window.handle(event) {
                Ok(None) => return,
                Ok(Some(outcome)) => Ok(outcome),
                Err(e) => Err(e),
            };
            self.text_window = None;
            let result = outcome.and_then(|outcome| match outcome {
                TextOutcome::Closed => Ok(()),
                TextOutcome::Picked(index) => self.paste_text(index),
            });
            if let Err(e) = result {
                show_error(&format!("{e:#}"));
            }
            self.after_subwindow_closed(event_loop);
            return;
        }
        if let Some(flash) = self.flash.as_mut().filter(|f| f.window_id() == id) {
            if event == WindowEvent::RedrawRequested {
                let _ = flash.draw();
            }
            return;
        }
        if let Some((window, _)) = self.history.as_mut().filter(|(w, _)| w.window_id() == id) {
            let outcome = match window.handle(event) {
                Ok(None) => return,
                Ok(Some(outcome)) => Ok(outcome),
                Err(e) => Err(e),
            };
            if matches!(outcome, Ok(HistoryOutcome::ToggleTrayMode)) {
                if let Err(e) = self.toggle_tray_resident(false) {
                    show_error(&format!("{e:#}"));
                }
                let is_tray = self.config.run_mode == RunMode::Tray;
                if let Some((window, _)) = self.history.as_mut()
                    && let Err(e) = window.set_tray_mode(is_tray)
                {
                    show_error(&format!("{e:#}"));
                }
                return;
            }
            if self.history.take().is_none() {
                return;
            }
            let result = outcome.and_then(|outcome| match outcome {
                HistoryOutcome::Closed => Ok(()),
                HistoryOutcome::NewCapture => {
                    self.pending_action = Some((Instant::now() + WINDOW_HIDE_DELAY, Action::RegionEdit));
                    Ok(())
                }
                HistoryOutcome::ToggleTrayMode => Ok(()),
                HistoryOutcome::Ocr { path } => copy_text_from(&path),
                HistoryOutcome::Pin { image } => {
                    let monitor = cursor_monitor(event_loop).context("모니터를 찾지 못했습니다")?;
                    let pin = PinWindow::open(event_loop, image, (monitor.position(), monitor.size()))?;
                    self.pins.push(pin);
                    Ok(())
                }
                HistoryOutcome::Picked { path, as_path, edited } => {
                    self.copy_from_history(&path, as_path, edited)
                }
            });
            if let Err(e) = result {
                show_error(&format!("{e:#}"));
            }
            self.after_subwindow_closed(event_loop);
            return;
        }
        let Some((overlay, _)) = self.selecting.as_mut().filter(|(o, _)| o.window_id() == id) else {
            return;
        };
        let outcome = match overlay.handle(event) {
            Ok(None) => return,
            Ok(Some(outcome)) => Ok(outcome),
            Err(e) => Err(e),
        };
        let Some((overlay, canvas)) = self.selecting.take() else {
            return;
        };
        drop(overlay);
        let result = outcome.and_then(|outcome| match outcome {
            Outcome::Cancelled => Ok(()),
            Outcome::Selected(rect) => {
                state::save_last_region(rect)?;
                let image = crop_from_canvas(&canvas, rect)?;
                self.finish(&image)?;
                if self.edit_after_capture {
                    self.open_history(event_loop)?;
                } else if self.return_to_main || self.tray.is_none() {
                    let (x, y) = (rect.x.max(canvas.bounds.x), rect.y.max(canvas.bounds.y));
                    self.show_flash(event_loop, x, y, &image)?;
                }
                Ok(())
            }
        });
        if let Err(e) = result {
            show_error(&format!("{e:#}"));
        }
        self.after_subwindow_closed(event_loop);
    }
}

fn build_menu(config: &Config, tray_mode: bool) -> Result<(Menu, CheckMenuItem, CheckMenuItem)> {
    let item = |action: Action| MenuItem::with_id(action.id(), action.label(config), true, None);
    let tray_mode_item = CheckMenuItem::with_id(
        Action::ToggleTrayMode.id(),
        Action::ToggleTrayMode.text(),
        true,
        tray_mode,
        None,
    );
    let autostart_on = autostart::app_exe()
        .and_then(|exe| autostart::is_enabled_for(&exe))
        .unwrap_or(false);
    let autostart_item = CheckMenuItem::with_id(
        Action::Autostart.id(),
        Action::Autostart.text(),
        true,
        autostart_on,
        None,
    );
    let menu = Menu::new();
    menu.append_items(&[
        &item(Action::ShowMain),
        &PredefinedMenuItem::separator(),
        &item(Action::Region),
        &item(Action::RegionEdit),
        &item(Action::Again),
        &item(Action::Full),
        &item(Action::LabSummary),
        &PredefinedMenuItem::separator(),
        &item(Action::History),
        &item(Action::TextHistory),
        &item(Action::OpenFolder),
        &PredefinedMenuItem::separator(),
        &item(Action::OpenConfig),
        &item(Action::ReloadConfig),
        &tray_mode_item,
        &autostart_item,
        &PredefinedMenuItem::separator(),
        &item(Action::Quit),
    ])
    .context("트레이 메뉴를 만들지 못했습니다")?;
    Ok((menu, tray_mode_item, autostart_item))
}

fn build_tray(config: &Config, tray_mode: bool) -> Result<(TrayIcon, CheckMenuItem, CheckMenuItem)> {
    let (menu, tray_mode_item, autostart_item) = build_menu(config, tray_mode)?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(APP_NAME)
        .with_icon(icon::tray_icon()?)
        .build()
        .context("트레이 아이콘을 만들지 못했습니다")?;
    Ok((tray, tray_mode_item, autostart_item))
}

fn copy_text_from(path: &Path) -> Result<()> {
    let image = image::open(path)
        .with_context(|| format!("이미지를 열지 못했습니다: {}", path.display()))?
        .to_rgba8();
    let text = ocr::recognize(&image)?;
    if text.trim().is_empty() {
        show_message("이 캡쳐에서 글자를 찾지 못했습니다.", false);
        return Ok(());
    }
    output::copy_text(&text)
}

fn open_with(program: &str, target: &Path) -> Result<()> {
    std::process::Command::new(program)
        .arg(target)
        .spawn()
        .with_context(|| format!("{program}을 실행하지 못했습니다"))?;
    Ok(())
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn close_handle(handle: Option<isize>) {
    if let Some(h) = handle {
        use windows_sys::Win32::Foundation::CloseHandle;
        // SAFETY: 유효한 Win32 핸들이 한 번만 닫힌다.
        unsafe {
            CloseHandle(h as _);
        }
    }
}

fn try_acquire_single_instance() -> Option<isize> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name = wide_null(SINGLE_INSTANCE_MUTEX);
    // SAFETY: 0으로 끝나는 UTF-16 문자열이다.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return None;
        }
        Some(handle as isize)
    }
}

fn signal_show_main() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let name = wide_null(SHOW_MAIN_EVENT);
    // SAFETY: 0으로 끝나는 UTF-16 문자열이고 연 핸들은 즉시 닫는다.
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !handle.is_null() {
            SetEvent(handle);
            CloseHandle(handle);
        }
    }
}

fn spawn_show_main_listener(proxy: EventLoopProxy<AppEvent>) -> Option<isize> {
    use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
    let name = wide_null(SHOW_MAIN_EVENT);
    // SAFETY: 자동 리셋 이름 붙은 이벤트를 생성해 대기 스레드에서 참조한다.
    let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let raw = handle as isize;
    std::thread::spawn(move || loop {
        // SAFETY: 이벤트 핸들은 앱이 살아 있는 동안 유지된다.
        let status = unsafe { WaitForSingleObject(raw as _, INFINITE) };
        if status != 0 {
            break;
        }
        if proxy.send_event(AppEvent::ShowMain).is_err() {
            break;
        }
    });
    Some(raw)
}

fn cursor_monitor(event_loop: &ActiveEventLoop) -> Option<MonitorHandle> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: 유효한 POINT를 가리키는 포인터를 넘긴다.
    let found = unsafe { GetCursorPos(&mut point) } != 0;
    event_loop
        .available_monitors()
        .find(|m| {
            let (pos, size) = (m.position(), m.size());
            found
                && point.x >= pos.x
                && point.x < pos.x + size.width as i32
                && point.y >= pos.y
                && point.y < pos.y + size.height as i32
        })
        .or_else(|| event_loop.primary_monitor())
        .or_else(|| event_loop.available_monitors().next())
}

fn show_error(message: &str) {
    show_message(message, true);
}

fn show_message(message: &str, is_error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    let icon = if is_error { MB_ICONERROR } else { MB_ICONINFORMATION };
    let (text, title) = (wide_null(message), wide_null(APP_NAME));
    // SAFETY: 두 문자열 모두 0으로 끝나는 UTF-16이다.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | icon | MB_SETFOREGROUND,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkeys_parse_and_are_distinct() {
        let config = Config::default();
        let mut ids: Vec<u32> = [
            Action::Region,
            Action::RegionEdit,
            Action::Again,
            Action::LabSummary,
            Action::History,
            Action::TextHistory,
        ]
        .into_iter()
        .map(|a| a.hotkey_text(&config).unwrap().parse::<HotKey>().unwrap().id())
        .collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 6);
    }

    #[test]
    fn hotkey_notation() {
        assert!("ctrl+shift+F9".parse::<HotKey>().is_ok());
        assert!("Ctrl+Alt+없는키".parse::<HotKey>().is_err());
    }

    #[test]
    fn action_ids_round_trip() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
    }
}
