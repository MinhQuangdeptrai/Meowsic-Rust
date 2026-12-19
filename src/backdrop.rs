use crate::theme::Mode;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Default)]
pub struct Backdrop {
    hwnd: isize,
    pub active: bool,
    pub fallback: bool,
}
impl Backdrop {
    pub fn new(cc: &eframe::CreationContext<'_>, force_fallback: bool) -> Self {
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
            _ => 0,
        };
        Self {
            hwnd,
            active: false,
            fallback: force_fallback,
        }
    }
    pub fn set(&mut self, mode: Mode) {
        self.active = false;
        #[cfg(windows)]
        {
            use windows::Win32::{Foundation::HWND, Graphics::Dwm::*, UI::Controls::MARGINS};
            if self.hwnd == 0
                || self.fallback
                || !eframe::egui_wgpu::winit::has_alpha_surface(self.hwnd)
            {
                return;
            }
            let hwnd = HWND(self.hwnd as *mut _);
            let glass = mode == Mode::Glass && transparency_enabled();
            let margin = -1;
            let frame = MARGINS {
                cxLeftWidth: margin,
                cxRightWidth: margin,
                cyTopHeight: margin,
                cyBottomHeight: margin,
            };
            // SAFETY: the root window owns the HWND throughout App::update.
            // All attribute data passed to DWM is a 32-bit integer on the stack.
            unsafe {
                let attr = |key, value: i32| {
                    DwmSetWindowAttribute(hwnd, key, (&value as *const i32).cast(), 4)
                };
                let _ = attr(
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    i32::from(mode != Mode::Light),
                );
                let _ = attr(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
                // Only system backdrop needs a full frame. Extending one over
                // an acrylic borderless window also paints native caption buttons.
                let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
                let _ = attr(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE.0);
                let accent = set_acrylic(hwnd, glass);
                self.active = glass
                    && (accent
                        || (DwmExtendFrameIntoClientArea(hwnd, &frame).is_ok()
                            && attr(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0).is_ok()));
            }
        }
    }
}

#[cfg(windows)]
fn transparency_enabled() -> bool {
    use windows::{Win32::System::Registry::*, core::w};
    let mut enabled = 1u32;
    let mut size = 4;
    // SAFETY: registry output is limited to the size of this local DWORD.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut enabled as *mut u32).cast()),
            Some(&mut size),
        )
    };
    result.is_err() || enabled != 0
}

#[cfg(windows)]
fn set_acrylic(hwnd: windows::Win32::Foundation::HWND, enabled: bool) -> bool {
    use windows::{
        Win32::{Foundation::HWND, System::LibraryLoader::*},
        core::{s, w},
    };
    // Optional User32 accent policy keeps the blurred backdrop when focus moves to another app.
    #[repr(C)]
    struct Policy {
        state: u32,
        flags: u32,
        abgr: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        key: u32,
        data: *mut Policy,
        size: usize,
    }
    type Apply = unsafe extern "system" fn(HWND, *mut Attribute) -> i32;
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACRYLIC: u32 = 4;
    let mut policy = Policy {
        state: if enabled { ACRYLIC } else { 0 },
        flags: 0,
        abgr: if enabled { 0x40271911 } else { 0 },
        animation: 0,
    };
    let mut attr = Attribute {
        key: WCA_ACCENT_POLICY,
        data: &mut policy,
        size: std::mem::size_of::<Policy>(),
    };
    // SAFETY: dynamically resolve the optional USER32 function, using its Win32 ABI.
    // Both C structs live until the call returns and the HWND belongs to this process.
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let apply: Apply = std::mem::transmute(proc);
        apply(hwnd, &mut attr) != 0
    }
}
