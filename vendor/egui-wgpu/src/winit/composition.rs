//! Meowsic patch: DX12 HWND surfaces only expose opaque alpha. Attach a visual
//! instead and commit the swap chain after wgpu has configured it.
use std::sync::Arc;
use windows::{
    core::Interface,
    Win32::{Foundation::HWND, Graphics::DirectComposition::*},
};
use winit::{raw_window_handle::{HasWindowHandle, RawWindowHandle}, window::Window};

thread_local! {
    static ACTIVE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

pub fn has_alpha_surface(hwnd: isize) -> bool {
    hwnd != 0 && ACTIVE.get() == hwnd
}

pub(super) struct Layer {
    _target: IDCompositionTarget,
    device: IDCompositionDevice,
    hwnd: isize,
    _window: Arc<Window>,
}

impl Layer {
    pub(super) fn create(instance: &wgpu::Instance, window: Arc<Window>) -> Option<(wgpu::Surface<'static>, Self)> {
        let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else { return None };
        let hwnd = raw.hwnd.get();
        // SAFETY: the window outlives both the target and surface. wgpu retains
        // a COM reference to the visual, and the target also owns its root.
        unsafe {
            let device: IDCompositionDevice = DCompositionCreateDevice(None).ok()?;
            let target = device.CreateTargetForHwnd(HWND(hwnd as *mut _), true).ok()?;
            let visual = device.CreateVisual().ok()?;
            target.SetRoot(&visual).ok()?;
            device.Commit().ok()?;
            let surface = instance.create_surface_unsafe(
                wgpu::SurfaceTargetUnsafe::CompositionVisual(visual.as_raw())
            ).ok()?;
            Some((surface, Self { _target: target, device, hwnd, _window: window }))
        }
    }

    pub(super) fn commit(&self) {
        // SAFETY: the device stays on the window thread for the layer lifetime.
        if unsafe { self.device.Commit() }.is_ok() {
            if ACTIVE.get()==0 { ACTIVE.set(self.hwnd); }
        } else if has_alpha_surface(self.hwnd) {
            ACTIVE.set(0);
        }
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        if has_alpha_surface(self.hwnd) { ACTIVE.set(0); }
    }
}
