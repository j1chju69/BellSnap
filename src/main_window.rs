//! 메인 런처 GUI 창 (BellSnap). ClearType 네이티브 텍스트로 선명하게 렌더링한다.

use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;

use anyhow::{Context, Result, anyhow};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Window, WindowButtons, WindowId};

use crate::annotate::Color;
use crate::config::Hotkeys;
use crate::icon;
use crate::ui_text::{Align, UiCanvas, WEIGHT_BOLD, WEIGHT_NORMAL, WEIGHT_SEMIBOLD};

const WIN_W: f64 = 480.0;
const WIN_H: f64 = 720.0;

// 다크 테마 팔레트 (히스토리 창과 통일).
const BG: u32 = 0x001B_1F27;
const HEADER_BG: u32 = 0x0015_1820;
const DIVIDER: u32 = 0x002B_3240;

const CARD_BG: u32 = 0x0025_2B37;
const CARD_HOVER: u32 = 0x002E_3646;
const CARD_BORDER: u32 = 0x0033_3C4D;

const PRIMARY_BG: u32 = 0x0025_63EB;
const PRIMARY_HOVER: u32 = 0x003B_82F6;
const PRIMARY_BORDER: u32 = 0x0060_A5FA;

const LAB_BG: u32 = 0x000F_766E;
const LAB_HOVER: u32 = 0x000D_9488;
const LAB_BORDER: u32 = 0x0014_B8A6;

const MINI_BG: u32 = 0x0025_2B37;
const MINI_HOVER: u32 = 0x0033_3C4D;

const MINIMIZE_BG: u32 = 0x001E_3A5F;
const MINIMIZE_HOVER: u32 = 0x0027_4D7E;
const MINIMIZE_BORDER: u32 = 0x003B_69A4;

const QUIT_BG: u32 = 0x0030_3642;
const QUIT_HOVER: u32 = 0x00B9_1C1C;
const QUIT_BORDER: u32 = 0x0046_4E5F;

const SWITCH_ON: u32 = 0x0016_A34A;
const SWITCH_OFF: u32 = 0x0047_5569;
const SWITCH_KNOB: u32 = 0x00FF_FFFF;

const TEXT_PRIMARY: Color = [0xF8, 0xFA, 0xFC];
const TEXT_MUTED: Color = [0x94, 0xA3, 0xB8];
const TEXT_SECTION: Color = [0xCB, 0xD5, 0xE1];
const TEXT_ATTRIB: Color = [0xCB, 0xD5, 0xE1];
const TEXT_WHITE: Color = [0xFF, 0xFF, 0xFF];
const TEXT_BLUE_SOFT: Color = [0xDB, 0xEA, 0xFE];
const TEXT_TEAL_SOFT: Color = [0xCC, 0xFB, 0xF1];

#[derive(Debug, Clone)]
pub struct MainWindowState {
    /// 설정 파일에 저장된 트레이 상주 여부 (`run_mode == RunMode::Tray`).
    pub tray_resident: bool,
    /// Windows 시작 시 자동 실행 등록 여부.
    pub autostart: bool,
    /// 단축키 표기용.
    pub hotkeys: Hotkeys,
    /// 하단 상태 줄 문구.
    pub status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainOutcome {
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
    ToggleTrayResident,
    ToggleAutostart,
    MinimizeToTray,
    CloseWindow,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonId {
    Region,
    RegionEdit,
    Again,
    Full,
    LabSummary,
    ReloadConfig,
    History,
    TextHistory,
    OpenFolder,
    OpenConfig,
    ToggleTrayResident,
    ToggleAutostart,
    MinimizeToTray,
    Quit,
}

impl ButtonId {
    fn to_outcome(self) -> MainOutcome {
        match self {
            Self::Region => MainOutcome::Region,
            Self::RegionEdit => MainOutcome::RegionEdit,
            Self::Again => MainOutcome::Again,
            Self::Full => MainOutcome::Full,
            Self::LabSummary => MainOutcome::LabSummary,
            Self::ReloadConfig => MainOutcome::ReloadConfig,
            Self::History => MainOutcome::History,
            Self::TextHistory => MainOutcome::TextHistory,
            Self::OpenFolder => MainOutcome::OpenFolder,
            Self::OpenConfig => MainOutcome::OpenConfig,
            Self::ToggleTrayResident => MainOutcome::ToggleTrayResident,
            Self::ToggleAutostart => MainOutcome::ToggleAutostart,
            Self::MinimizeToTray => MainOutcome::MinimizeToTray,
            Self::Quit => MainOutcome::Quit,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy)]
struct Control {
    id: ButtonId,
    rect: Rect,
}

#[derive(Debug, Clone)]
struct Layout {
    width: i32,
    height: i32,
    header_h: i32,
    footer_y: i32,
    status_y: i32,
    status_h: i32,
    icon_x: i32,
    icon_y: i32,
    icon_size: i32,
    pad: i32,
    sec_h: i32,
    sec_capture_y: i32,
    sec_tools_y: i32,
    sec_settings_y: i32,
    controls: Vec<Control>,
}

impl Layout {
    fn new(size: (u32, u32), scale: f64) -> Self {
        let px = |v: f64| ((v * scale).round() as i32).max(1);
        let pxy = |x: f64, y: f64, w: f64, h: f64| Rect {
            x: px(x),
            y: px(y),
            w: px(w),
            h: px(h),
        };

        let width = (size.0 as i32).max(px(WIN_W));
        let height = (size.1 as i32).max(px(WIN_H));
        let pad = px(20.0);
        let full_w = 440.0;
        let half_w = 215.0;
        let col2_x = 20.0 + half_w + 10.0;

        let controls = vec![
            // 캡쳐 2x2 카드 + Lab. 요약
            Control { id: ButtonId::Region, rect: pxy(20.0, 110.0, half_w, 64.0) },
            Control { id: ButtonId::RegionEdit, rect: pxy(col2_x, 110.0, half_w, 64.0) },
            Control { id: ButtonId::Again, rect: pxy(20.0, 184.0, half_w, 64.0) },
            Control { id: ButtonId::Full, rect: pxy(col2_x, 184.0, half_w, 64.0) },
            Control { id: ButtonId::LabSummary, rect: pxy(20.0, 258.0, full_w, 58.0) },
            // 도구 및 기록 섹션 헤더 우측 새로고침 + 2x2 카드
            Control { id: ButtonId::ReloadConfig, rect: pxy(330.0, 331.0, 130.0, 24.0) },
            Control { id: ButtonId::History, rect: pxy(20.0, 360.0, half_w, 54.0) },
            Control { id: ButtonId::TextHistory, rect: pxy(col2_x, 360.0, half_w, 54.0) },
            Control { id: ButtonId::OpenFolder, rect: pxy(20.0, 424.0, half_w, 54.0) },
            Control { id: ButtonId::OpenConfig, rect: pxy(col2_x, 424.0, half_w, 54.0) },
            // 실행 설정 토글 행 2개
            Control { id: ButtonId::ToggleTrayResident, rect: pxy(20.0, 518.0, full_w, 50.0) },
            Control { id: ButtonId::ToggleAutostart, rect: pxy(20.0, 576.0, full_w, 50.0) },
            // 하단 버튼 2개
            Control { id: ButtonId::MinimizeToTray, rect: pxy(20.0, 670.0, 262.0, 36.0) },
            Control { id: ButtonId::Quit, rect: pxy(292.0, 670.0, 168.0, 36.0) },
        ];

        Self {
            width,
            height,
            header_h: px(74.0),
            footer_y: px(638.0),
            status_y: px(644.0),
            status_h: px(20.0),
            icon_x: pad,
            icon_y: px(17.0),
            icon_size: px(40.0),
            pad,
            sec_h: px(20.0),
            sec_capture_y: px(86.0),
            sec_tools_y: px(333.0),
            sec_settings_y: px(494.0),
            controls,
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<ButtonId> {
        self.controls.iter().find(|c| c.rect.contains(x, y)).map(|c| c.id)
    }
}

pub struct MainWindow {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    canvas: UiCanvas,
    scale: f64,
    layout: Layout,
    state: MainWindowState,
    cursor: (i32, i32),
    hovered: Option<ButtonId>,
    header_icon: Option<(Vec<u8>, i32)>,
}

impl MainWindow {
    pub fn open(
        event_loop: &ActiveEventLoop,
        area: (PhysicalPosition<i32>, PhysicalSize<u32>),
        scale: f64,
        state: MainWindowState,
    ) -> Result<Self> {
        let (origin, monitor) = area;
        let width = (WIN_W * scale).round() as u32;
        let height = (WIN_H * scale).round() as u32;
        let x = origin.x + (monitor.width as i32 - width as i32) / 2;
        let y = origin.y + (monitor.height as i32 - height as i32) / 2;

        let attrs = Window::default_attributes()
            .with_title("BellSnap")
            .with_window_icon(icon::window_icon().ok())
            .with_taskbar_icon(icon::taskbar_icon().ok())
            .with_resizable(false)
            .with_enabled_buttons(WindowButtons::CLOSE | WindowButtons::MINIMIZE)
            .with_visible(false)
            .with_position(PhysicalPosition::new(x, y))
            .with_inner_size(PhysicalSize::new(width, height));

        let window = Rc::new(
            event_loop
                .create_window(attrs)
                .context("메인 창을 만들지 못했습니다")?,
        );
        let context = softbuffer::Context::new(window.clone())
            .map_err(|e| anyhow!("그리기 컨텍스트 생성 실패: {e}"))?;
        let surface = softbuffer::Surface::new(&context, window.clone())
            .map_err(|e| anyhow!("그리기 표면 생성 실패: {e}"))?;

        let actual = window.inner_size();
        let layout = Layout::new((actual.width, actual.height), scale);
        let canvas = UiCanvas::new(layout.width, layout.height)?;
        let header_icon = load_header_icon(layout.icon_size);

        let mut this = Self {
            window,
            surface,
            canvas,
            scale,
            layout,
            state,
            cursor: (-1, -1),
            hovered: None,
            header_icon,
        };
        this.draw()?;
        this.window.set_visible(true);
        this.window.focus_window();
        Ok(this)
    }

    pub fn window_id(&self) -> WindowId {
        self.window.id()
    }

    pub fn focus(&self) {
        self.window.set_minimized(false);
        self.window.focus_window();
    }

    pub fn update_state(&mut self, state: MainWindowState) -> Result<()> {
        self.state = state;
        self.draw()
    }

    pub fn handle(&mut self, event: WindowEvent) -> Result<Option<MainOutcome>> {
        match event {
            WindowEvent::CloseRequested => return Ok(Some(MainOutcome::CloseWindow)),
            WindowEvent::Resized(size) => {
                self.layout = Layout::new((size.width, size.height), self.scale);
                self.header_icon = load_header_icon(self.layout.icon_size);
                self.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, mut inner_size_writer } => {
                self.scale = scale_factor;
                let w = (WIN_W * scale_factor).round() as u32;
                let h = (WIN_H * scale_factor).round() as u32;
                let _ = inner_size_writer.request_inner_size(PhysicalSize::new(w, h));
                self.layout = Layout::new((w, h), scale_factor);
                self.header_icon = load_header_icon(self.layout.icon_size);
                self.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x.round() as i32, position.y.round() as i32);
                let next = self.layout.hit(self.cursor.0, self.cursor.1);
                if next != self.hovered {
                    self.hovered = next;
                    self.window.set_cursor(if next.is_some() {
                        CursorIcon::Pointer
                    } else {
                        CursorIcon::Default
                    });
                    self.window.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if self.hovered.take().is_some() {
                    self.window.set_cursor(CursorIcon::Default);
                    self.window.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(id) = self.layout.hit(self.cursor.0, self.cursor.1) {
                    return Ok(Some(id.to_outcome()));
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let outcome = match code {
                        KeyCode::Escape => Some(MainOutcome::CloseWindow),
                        KeyCode::Digit1 | KeyCode::Numpad1 => Some(MainOutcome::Region),
                        KeyCode::Digit2 | KeyCode::Numpad2 => Some(MainOutcome::RegionEdit),
                        KeyCode::Digit3 | KeyCode::Numpad3 => Some(MainOutcome::Again),
                        KeyCode::Digit4 | KeyCode::Numpad4 => Some(MainOutcome::Full),
                        KeyCode::KeyL => Some(MainOutcome::LabSummary),
                        KeyCode::Digit5 | KeyCode::Numpad5 | KeyCode::KeyH => {
                            Some(MainOutcome::History)
                        }
                        KeyCode::Digit6 | KeyCode::Numpad6 | KeyCode::KeyT => {
                            Some(MainOutcome::TextHistory)
                        }
                        KeyCode::KeyM => Some(MainOutcome::MinimizeToTray),
                        _ => None,
                    };
                    if outcome.is_some() {
                        return Ok(outcome);
                    }
                }
            }
            WindowEvent::RedrawRequested => self.draw()?,
            _ => {}
        }
        Ok(None)
    }

    fn draw(&mut self) -> Result<()> {
        let layout = &self.layout;
        self.surface
            .resize(
                NonZeroU32::new(layout.width as u32).context("창 너비가 0입니다")?,
                NonZeroU32::new(layout.height as u32).context("창 높이가 0입니다")?,
            )
            .map_err(|e| anyhow!("그리기 표면 크기 조정 실패: {e}"))?;

        render_into_canvas(
            &mut self.canvas,
            layout,
            self.scale,
            &self.state,
            self.hovered,
            self.header_icon.as_ref(),
        )?;

        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|e| anyhow!("그리기 버퍼를 얻지 못했습니다: {e}"))?;
        if buffer.len() != (layout.width * layout.height) as usize {
            return Ok(());
        }
        self.canvas.copy_to(&mut buffer);
        buffer
            .present()
            .map_err(|e| anyhow!("화면에 그리지 못했습니다: {e}"))
    }
}

/// 창을 띄우지 않고 메인 화면을 PNG로 렌더링한다 (시각 검증용).
pub fn render_preview_png(path: &Path, scale: f64, state: &MainWindowState) -> Result<()> {
    let w = (WIN_W * scale).round() as u32;
    let h = (WIN_H * scale).round() as u32;
    let layout = Layout::new((w, h), scale);
    let mut canvas = UiCanvas::new(layout.width, layout.height)?;
    let header_icon = load_header_icon(layout.icon_size);
    render_into_canvas(&mut canvas, &layout, scale, state, None, header_icon.as_ref())?;

    let mut rgba = vec![0u8; (layout.width * layout.height * 4) as usize];
    for (p, dst) in canvas.pixels().iter().zip(rgba.chunks_exact_mut(4)) {
        dst[0] = ((p >> 16) & 0xFF) as u8;
        dst[1] = ((p >> 8) & 0xFF) as u8;
        dst[2] = (p & 0xFF) as u8;
        dst[3] = 255;
    }
    let img = image::RgbaImage::from_raw(layout.width as u32, layout.height as u32, rgba)
        .context("미리보기 이미지 생성 실패")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    img.save(path).context("미리보기 PNG 저장 실패")
}

fn render_into_canvas(
    canvas: &mut UiCanvas,
    layout: &Layout,
    scale: f64,
    state: &MainWindowState,
    hovered: Option<ButtonId>,
    header_icon: Option<&(Vec<u8>, i32)>,
) -> Result<()> {
    let px = |v: f64| ((v * scale).round() as i32).max(1);
    let s = scale as f32;
    let r_card = (10.0 * s).round().max(4.0);
    let r_btn = (8.0 * s).round().max(3.0);

    canvas.resize(layout.width, layout.height)?;

    // 1단계: 배경, 구분선, 아이콘, 둥근 카드/버튼/스위치를 픽셀 버퍼에 직접 그린다.
    {
        let mut frame = Frame::new(canvas.pixels_mut(), layout.width, layout.height);
        frame.fill_rect(0, 0, layout.width, layout.height, BG);
        frame.fill_rect(0, 0, layout.width, layout.header_h, HEADER_BG);
        frame.fill_rect(0, layout.header_h - 1, layout.width, 1, DIVIDER);
        frame.fill_rect(0, layout.footer_y, layout.width, 1, DIVIDER);

        if let Some((rgba, sz)) = header_icon {
            frame.blit_rgba(rgba, *sz, *sz, layout.icon_x, layout.icon_y);
        }

        for control in &layout.controls {
            let hover = hovered == Some(control.id);
            let rect = control.rect;
            match control.id {
                ButtonId::Region => {
                    let bg = if hover { PRIMARY_HOVER } else { PRIMARY_BG };
                    frame.fill_rounded_bordered(rect, r_card, bg, PRIMARY_BORDER);
                }
                ButtonId::LabSummary => {
                    let bg = if hover { LAB_HOVER } else { LAB_BG };
                    frame.fill_rounded_bordered(rect, r_card, bg, LAB_BORDER);
                }
                ButtonId::ReloadConfig => {
                    let bg = if hover { MINI_HOVER } else { MINI_BG };
                    frame.fill_rounded_bordered(rect, (6.0 * s).max(2.0), bg, CARD_BORDER);
                }
                ButtonId::ToggleTrayResident => {
                    let bg = if hover { CARD_HOVER } else { CARD_BG };
                    frame.fill_rounded_bordered(rect, r_card, bg, CARD_BORDER);
                    draw_switch_track(&mut frame, rect, state.tray_resident, s);
                }
                ButtonId::ToggleAutostart => {
                    let bg = if hover { CARD_HOVER } else { CARD_BG };
                    frame.fill_rounded_bordered(rect, r_card, bg, CARD_BORDER);
                    draw_switch_track(&mut frame, rect, state.autostart, s);
                }
                ButtonId::MinimizeToTray => {
                    let bg = if hover { MINIMIZE_HOVER } else { MINIMIZE_BG };
                    frame.fill_rounded_bordered(rect, r_btn, bg, MINIMIZE_BORDER);
                }
                ButtonId::Quit => {
                    let bg = if hover { QUIT_HOVER } else { QUIT_BG };
                    let border = if hover { QUIT_HOVER } else { QUIT_BORDER };
                    frame.fill_rounded_bordered(rect, r_btn, bg, border);
                }
                _ => {
                    let bg = if hover { CARD_HOVER } else { CARD_BG };
                    frame.fill_rounded_bordered(rect, r_card, bg, CARD_BORDER);
                }
            }
        }
    }

    // 2단계: 모든 텍스트를 Windows 네이티브 ClearType으로 선명하게 그린다.
    let title_x = layout.icon_x + layout.icon_size + px(12.0);
    let attrib_w = px(196.0);
    let attrib_x = layout.width - layout.pad - attrib_w;
    let title_w = (attrib_x - title_x - px(8.0)).max(80);

    canvas.draw_text("BellSnap", title_x, px(15.0), title_w, px(28.0), px(22.0), WEIGHT_BOLD, TEXT_PRIMARY, Align::Left);
    canvas.draw_text("화면 캡쳐 및 편집 도구", title_x, px(43.0), title_w, px(18.0), px(12.0), WEIGHT_NORMAL, TEXT_MUTED, Align::Left);
    canvas.draw_text("Produced by Chun Jong-Un", attrib_x, px(24.0), attrib_w, px(24.0), px(12.0), WEIGHT_SEMIBOLD, TEXT_ATTRIB, Align::Right);

    let content_w = layout.width - layout.pad * 2;
    canvas.draw_text("캡쳐", layout.pad, layout.sec_capture_y, content_w, layout.sec_h, px(13.0), WEIGHT_SEMIBOLD, TEXT_SECTION, Align::Left);
    canvas.draw_text("도구 및 기록", layout.pad, layout.sec_tools_y, px(220.0), layout.sec_h, px(13.0), WEIGHT_SEMIBOLD, TEXT_SECTION, Align::Left);
    canvas.draw_text("실행 설정", layout.pad, layout.sec_settings_y, content_w, layout.sec_h, px(13.0), WEIGHT_SEMIBOLD, TEXT_SECTION, Align::Left);

    for control in &layout.controls {
        let rect = control.rect;
        match control.id {
            ButtonId::Region => {
                let sub = hotkey_or(&state.hotkeys.region, "드래그로 영역 선택");
                draw_card_text(canvas, rect, "영역 캡쳐", &sub, TEXT_WHITE, TEXT_BLUE_SOFT, scale, 14.0);
            }
            ButtonId::RegionEdit => {
                let sub = hotkey_or(&state.hotkeys.region_edit, "캡쳐 후 편집기 열기");
                draw_card_text(canvas, rect, "영역 캡쳐 후 편집", &sub, TEXT_PRIMARY, TEXT_MUTED, scale, 14.0);
            }
            ButtonId::Again => {
                let sub = hotkey_or(&state.hotkeys.again, "직전 선택 영역");
                draw_card_text(canvas, rect, "같은 영역 다시 캡쳐", &sub, TEXT_PRIMARY, TEXT_MUTED, scale, 14.0);
            }
            ButtonId::Full => {
                draw_card_text(canvas, rect, "주 모니터 전체 캡쳐", "전체 화면 즉시 저장", TEXT_PRIMARY, TEXT_MUTED, scale, 14.0);
            }
            ButtonId::LabSummary => {
                let sub = match state.hotkeys.lab_summary.trim() {
                    "" => "클립보드 EMR 검사표를 경과기록 형식으로 변환해 복사".to_string(),
                    hk => format!("{hk} · 클립보드 EMR 검사표를 경과기록 형식으로 변환"),
                };
                draw_card_text(canvas, rect, "Lab. 요약", &sub, TEXT_WHITE, TEXT_TEAL_SOFT, scale, 14.0);
            }
            ButtonId::ReloadConfig => {
                canvas.draw_text(
                    "설정 다시 불러오기",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    px(12.0),
                    WEIGHT_SEMIBOLD,
                    TEXT_SECTION,
                    Align::Center,
                );
            }
            ButtonId::History => {
                let sub = hotkey_or(&state.hotkeys.history, "목록 보기 및 주석 편집");
                draw_card_text(canvas, rect, "캡쳐 히스토리 / 편집기", &sub, TEXT_PRIMARY, TEXT_MUTED, scale, 13.0);
            }
            ButtonId::TextHistory => {
                let sub = hotkey_or(&state.hotkeys.text_history, "클립보드 텍스트 기록");
                draw_card_text(canvas, rect, "복사한 텍스트 히스토리", &sub, TEXT_PRIMARY, TEXT_MUTED, scale, 13.0);
            }
            ButtonId::OpenFolder => {
                draw_card_text(canvas, rect, "저장 폴더 열기", "탐색기에서 캡쳐 확인", TEXT_PRIMARY, TEXT_MUTED, scale, 13.0);
            }
            ButtonId::OpenConfig => {
                draw_card_text(canvas, rect, "설정 파일 열기", "config.toml 편집", TEXT_PRIMARY, TEXT_MUTED, scale, 13.0);
            }
            ButtonId::ToggleTrayResident => {
                let desc = if state.tray_resident {
                    "창을 닫으면 트레이로 숨김 · 전역 단축키 사용"
                } else {
                    "앱을 실행할 때에만 작동 · 창을 닫으면 종료"
                };
                draw_toggle_text(canvas, rect, "시스템 트레이에 상주", desc, scale);
            }
            ButtonId::ToggleAutostart => {
                let desc = if state.autostart {
                    "Windows 로그인 시 트레이 상주로 자동 시작"
                } else {
                    "자동 시작 안 함 (켜면 트레이 상주 모드 사용)"
                };
                draw_toggle_text(canvas, rect, "Windows 시작 시 자동 실행", desc, scale);
            }
            ButtonId::MinimizeToTray => {
                canvas.draw_text(
                    "시스템 트레이로 최소화",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    px(13.0),
                    WEIGHT_SEMIBOLD,
                    TEXT_WHITE,
                    Align::Center,
                );
            }
            ButtonId::Quit => {
                canvas.draw_text(
                    "완전 종료",
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    px(13.0),
                    WEIGHT_SEMIBOLD,
                    TEXT_WHITE,
                    Align::Center,
                );
            }
        }
    }

    canvas.draw_text(
        &state.status,
        layout.pad,
        layout.status_y,
        content_w,
        layout.status_h,
        px(12.0),
        WEIGHT_NORMAL,
        TEXT_MUTED,
        Align::Left,
    );

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_card_text(
    canvas: &mut UiCanvas,
    rect: Rect,
    title: &str,
    sub: &str,
    title_color: Color,
    sub_color: Color,
    scale: f64,
    title_pt: f64,
) {
    let px = |v: f64| ((v * scale).round() as i32).max(1);
    let pad_x = px(14.0);
    let text_x = rect.x + pad_x;
    let max_w = (rect.w - pad_x * 2).max(20);
    let title_h = px(20.0);
    let sub_h = px(16.0);
    let gap = px(3.0);
    let top = rect.y + (rect.h - (title_h + gap + sub_h)) / 2;

    canvas.draw_text(title, text_x, top, max_w, title_h, px(title_pt), WEIGHT_SEMIBOLD, title_color, Align::Left);
    canvas.draw_text(sub, text_x, top + title_h + gap, max_w, sub_h, px(12.0), WEIGHT_NORMAL, sub_color, Align::Left);
}

fn draw_toggle_text(canvas: &mut UiCanvas, rect: Rect, title: &str, desc: &str, scale: f64) {
    let px = |v: f64| ((v * scale).round() as i32).max(1);
    let sw_w = px(46.0);
    let pad_x = px(14.0);
    let text_x = rect.x + pad_x;
    let max_w = (rect.w - pad_x * 2 - sw_w - px(10.0)).max(40);
    let title_h = px(18.0);
    let desc_h = px(15.0);
    let gap = px(2.0);
    let top = rect.y + (rect.h - (title_h + gap + desc_h)) / 2;

    canvas.draw_text(title, text_x, top, max_w, title_h, px(13.0), WEIGHT_SEMIBOLD, TEXT_PRIMARY, Align::Left);
    canvas.draw_text(desc, text_x, top + title_h + gap, max_w, desc_h, px(11.5), WEIGHT_NORMAL, TEXT_MUTED, Align::Left);
}

fn draw_switch_track(frame: &mut Frame<'_>, rect: Rect, on: bool, s: f32) {
    let sw_w = (46.0 * s).round() as i32;
    let sw_h = (24.0 * s).round() as i32;
    let sw_x = rect.x + rect.w - (14.0 * s).round() as i32 - sw_w;
    let sw_y = rect.y + (rect.h - sw_h) / 2;
    let sw_rect = Rect { x: sw_x, y: sw_y, w: sw_w, h: sw_h };
    frame.fill_rounded(sw_rect, sw_h as f32 / 2.0, if on { SWITCH_ON } else { SWITCH_OFF });

    let inset = (3.0 * s).round().max(2.0) as i32;
    let knob_d = (sw_h - inset * 2).max(4);
    let knob_x = if on { sw_x + sw_w - inset - knob_d } else { sw_x + inset };
    let knob_y = sw_y + inset;
    frame.fill_rounded(
        Rect { x: knob_x, y: knob_y, w: knob_d, h: knob_d },
        knob_d as f32 / 2.0,
        SWITCH_KNOB,
    );
}

fn hotkey_or(hotkey: &str, fallback: &str) -> String {
    let trimmed = hotkey.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn load_header_icon(target_size: i32) -> Option<(Vec<u8>, i32)> {
    let size = target_size.max(8) as u32;
    let (rgba, w, h) = icon::decode_frame(64).ok()?;
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let resized = image::imageops::resize(&img, size, size, image::imageops::FilterType::CatmullRom);
    Some((resized.into_raw(), size as i32))
}

struct Frame<'a> {
    pixels: &'a mut [u32],
    width: i32,
    height: i32,
}

impl<'a> Frame<'a> {
    fn new(pixels: &'a mut [u32], width: i32, height: i32) -> Self {
        Self { pixels, width, height }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let x0 = x.clamp(0, self.width);
        let y0 = y.clamp(0, self.height);
        let x1 = (x + w).clamp(0, self.width);
        let y1 = (y + h).clamp(0, self.height);
        for yy in y0..y1 {
            let row = (yy * self.width) as usize;
            self.pixels[row + x0 as usize..row + x1 as usize].fill(color);
        }
    }

    fn fill_rounded(&mut self, rect: Rect, radius: f32, color: u32) {
        let r = radius.min(rect.w as f32 / 2.0).min(rect.h as f32 / 2.0).max(0.0);
        let rgb = [
            ((color >> 16) & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            (color & 0xFF) as u8,
        ];
        let x0 = rect.x.clamp(0, self.width);
        let y0 = rect.y.clamp(0, self.height);
        let x1 = (rect.x + rect.w).clamp(0, self.width);
        let y1 = (rect.y + rect.h).clamp(0, self.height);
        let cx = rect.x as f32 + rect.w as f32 / 2.0;
        let cy = rect.y as f32 + rect.h as f32 / 2.0;
        let bx = rect.w as f32 / 2.0 - r;
        let by = rect.h as f32 / 2.0 - r;

        for y in y0..y1 {
            let py = (y as f32 + 0.5 - cy).abs() - by;
            let row = (y * self.width) as usize;
            for x in x0..x1 {
                let px = (x as f32 + 0.5 - cx).abs() - bx;
                let dist = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov >= 0.999 {
                    self.pixels[row + x as usize] = color;
                } else if cov > 0.001 {
                    let alpha = (cov * 255.0).round() as u8;
                    let idx = row + x as usize;
                    let dst = self.pixels[idx];
                    let nr = crate::annotate::mix(((dst >> 16) & 0xFF) as u8, rgb[0], alpha);
                    let ng = crate::annotate::mix(((dst >> 8) & 0xFF) as u8, rgb[1], alpha);
                    let nb = crate::annotate::mix((dst & 0xFF) as u8, rgb[2], alpha);
                    self.pixels[idx] = (nr as u32) << 16 | (ng as u32) << 8 | nb as u32;
                }
            }
        }
    }

    fn fill_rounded_bordered(&mut self, rect: Rect, radius: f32, fill: u32, border: u32) {
        self.fill_rounded(rect, radius, border);
        let inner = Rect {
            x: rect.x + 1,
            y: rect.y + 1,
            w: (rect.w - 2).max(1),
            h: (rect.h - 2).max(1),
        };
        self.fill_rounded(inner, (radius - 1.0).max(0.0), fill);
    }

    fn blit_rgba(&mut self, rgba: &[u8], w: i32, h: i32, ox: i32, oy: i32) {
        for y in 0..h {
            let dy = oy + y;
            if dy < 0 || dy >= self.height {
                continue;
            }
            for x in 0..w {
                let dx = ox + x;
                if dx < 0 || dx >= self.width {
                    continue;
                }
                let si = ((y * w + x) * 4) as usize;
                let a = rgba[si + 3];
                if a == 0 {
                    continue;
                }
                let di = (dy * self.width + dx) as usize;
                if a == 255 {
                    self.pixels[di] =
                        (rgba[si] as u32) << 16 | (rgba[si + 1] as u32) << 8 | rgba[si + 2] as u32;
                } else {
                    let dst = self.pixels[di];
                    let r = crate::annotate::mix(((dst >> 16) & 0xFF) as u8, rgba[si], a);
                    let g = crate::annotate::mix(((dst >> 8) & 0xFF) as u8, rgba[si + 1], a);
                    let b = crate::annotate::mix((dst & 0xFF) as u8, rgba[si + 2], a);
                    self.pixels[di] = (r as u32) << 16 | (g as u32) << 8 | b as u32;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
    }

    #[test]
    fn layout_controls_fit_and_do_not_overlap() {
        for scale in [1.0, 1.5] {
            let w = (WIN_W * scale).round() as u32;
            let h = (WIN_H * scale).round() as u32;
            let layout = Layout::new((w, h), scale);
            for (i, a) in layout.controls.iter().enumerate() {
                assert!(a.rect.x >= 0 && a.rect.y >= 0, "control {i} out of bounds");
                assert!(a.rect.x + a.rect.w <= layout.width, "control {i} overflows right");
                assert!(a.rect.y + a.rect.h <= layout.height, "control {i} overflows bottom");
                assert_eq!(
                    layout.hit(a.rect.x + a.rect.w / 2, a.rect.y + a.rect.h / 2),
                    Some(a.id),
                    "center hit-test failed for {:?}",
                    a.id
                );
                for b in &layout.controls[i + 1..] {
                    assert!(
                        !rects_overlap(a.rect, b.rect),
                        "controls {:?} and {:?} overlap at scale {scale}",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    #[test]
    fn renders_preview_when_requested() {
        if let Some(path) = std::env::var_os("BELLSNAP_PREVIEW_PATH") {
            let state = MainWindowState {
                tray_resident: false,
                autostart: false,
                hotkeys: Hotkeys::default(),
                status: "저장 폴더: C:\\Users\\Pictures\\Captures".to_string(),
            };
            render_preview_png(Path::new(&path), 1.0, &state).unwrap();
        }
    }
}
