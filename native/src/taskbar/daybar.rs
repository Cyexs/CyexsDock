//! The dock's calendar in its flyout: opening it, and the mouse and the
//! keyboard while it is open (`calendar::dock` draws it).

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_LWIN};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer, WM_CHAR, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER};

use super::buttons::{OpenFlyout, now_ms};
use super::flyout::{self, Flyout, FlyoutKind};
use super::{BarHit, Host, WM_MOUSELEAVE, point, track_leave};
use crate::calendar::dock::{After, DockCalendar, SIZE};
use crate::controls::system::send_keys;
use crate::layout::RectI;
use crate::log;
use windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE;

/// The next frame of a month sliding in (on the flyout).
const TIMER_SLIDE: usize = 18;
const FRAME_MS: u32 = 10;

/// Win+N: Windows' own notifications and calendar.
pub(super) fn windows_notifications() {
    send_keys(&[VK_LWIN.0, u16::from(b'N')]);
}

impl Host {
    /// A click on the clock of dock `i`, or "Calendar" in its menu.
    pub(super) fn toggle_calendar(&mut self, i: usize) {
        let kind = FlyoutKind::Calendar;
        if let Some(f) = self.flyout.as_ref().filter(|f| f.flyout.kind == kind) {
            let same = f.bar == i;
            self.close_flyout();
            if same {
                return;
            }
        }
        let last = self.last_close.as_ref().filter(|(_, b, _)| *b == i).map(|(k, _, t)| (k, *t));
        if !flyout::should_reopen(last, &kind, now_ms()) {
            return;
        }
        let bar = &self.bars[i];
        // Without a clock on the dock it comes out of the dock's middle.
        let r = bar.rect;
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let anchor = bar.part_on_screen(BarHit::Clock).unwrap_or(RectI { left: cx - 1, top: cy - 1, right: cx + 1, bottom: cy + 1 });
        match Flyout::open(&self.dev, &self.theme, kind, anchor, &bar.monitor, self.side, SIZE) {
            Ok(f) => {
                let mut open = OpenFlyout::calendar(f, i, anchor, DockCalendar::open(&self.tx));
                self.draw_calendar(&mut open);
                open.flyout.show();
                self.replace_flyout(open);
            }
            Err(e) => log::debug(&format!("dock calendar failed: {e}")),
        }
    }

    fn draw_calendar(&self, f: &mut OpenFlyout) {
        let Some(c) = &mut f.calendar else { return };
        if let Err(e) = f.flyout.draw(&self.dev, &self.text, &self.theme, |p| c.draw(p)) {
            log::debug(&format!("dock calendar draw failed: {e}"));
        }
        if c.moving() {
            unsafe {
                SetTimer(Some(f.flyout.hwnd), TIMER_SLIDE, FRAME_MS, None);
            }
        }
    }

    /// Draws the open calendar again: its events or reminders have changed.
    pub(super) fn refresh_calendar(&mut self) {
        let Some(mut f) = self.flyout.take() else { return };
        self.draw_calendar(&mut f);
        self.flyout = Some(f);
    }

    /// Messages for the open calendar; false: not one of its own.
    pub(super) fn on_calendar(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
        let Some(f) = self.flyout.as_mut() else { return false };
        let hwnd = f.flyout.hwnd;
        let Some(c) = &mut f.calendar else { return false };
        let at = |f: &Flyout| {
            let (x, y) = point(lp);
            f.to_dip(x, y)
        };
        let changed = match msg {
            WM_LBUTTONUP => {
                let (x, y) = at(&f.flyout);
                match c.click(x, y, hwnd) {
                    After::Nothing => false,
                    After::Draw => true,
                    After::Notifications => {
                        self.close_flyout();
                        windows_notifications();
                        return true;
                    }
                }
            }
            WM_MOUSEWHEEL => {
                // The wheel tells where on the screen the pointer is.
                let (x, y) = point(lp);
                let mut p = windows::Win32::Foundation::POINT { x, y };
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p);
                }
                c.wheel(i32::from((wp.0 >> 16) as u16 as i16), f.flyout.to_dip(p.x, p.y).0)
            }
            WM_KEYDOWN => c.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => char::from_u32(wp.0 as u32).is_some_and(|ch| c.typed(ch, hwnd)),
            WM_TIMER if wp.0 == TIMER_SLIDE => {
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_SLIDE);
                }
                c.moving()
            }
            WM_MOUSEMOVE => {
                if !f.tracking {
                    track_leave(hwnd, TME_LEAVE);
                    f.tracking = true;
                }
                let (x, y) = at(&f.flyout);
                let over = c.over(x, y);
                if over != f.lit {
                    f.lit = over;
                    f.flyout.show_light(over, &self.theme);
                }
                return true;
            }
            WM_MOUSELEAVE => {
                f.tracking = false;
                f.lit = None;
                f.flyout.show_light(None, &self.theme);
                return true;
            }
            _ => return false,
        };
        if changed {
            // What was under the pointer may be something else now.
            f.lit = None;
            f.flyout.show_light(None, &self.theme);
            self.refresh_calendar();
        }
        true
    }
}
