//! Start the GUI on a graphics backend that works, retrying once on another when the first fails to start.
//!
//! - Windows: eframe's default first, then Vulkan. Under Wine, FXC can open a DX12 device and then
//!   fail to compile the egui shaders. wgpu reports that as an uncaptured error, and its default
//!   handler panics instead of returning one, so there a panic counts as a failed start just like an
//!   `eframe::Error::Wgpu`, as long as the app was not created yet. winit on Windows resets its event
//!   loop before re-raising a panic, and eframe keeps that loop (`run_and_return`), so the retry can
//!   reuse it.
//! - Linux: Vulkan first, then OpenGL. eframe's default asks wgpu for both, and setting up the GL
//!   backend loads the whole Mesa GL driver (~40 MB resident) next to the Vulkan one the window
//!   uses anyway. GL is only needed where Vulkan is missing (old GPUs, some VMs).
//!
//! The fallback is tried only after the real start fails, so a working setup starts once, with
//! eframe's own adapter choice for the window's surface. A window made again later (the app ran in
//! the background) starts straight on the setup that worked, left in `options`.

use std::{
    any::Any,
    cell::Cell,
    panic::{self, AssertUnwindSafe},
};

use eframe::{egui_wgpu, wgpu};

use crate::app::FluffyFrameApp;

/// Backends of the first start (`None`: eframe's default) and of the retry.
#[cfg(windows)]
const FIRST: Option<wgpu::Backends> = None;
#[cfg(windows)]
const FALLBACK: wgpu::Backends = wgpu::Backends::VULKAN;
#[cfg(target_os = "linux")]
const FIRST: Option<wgpu::Backends> = Some(wgpu::Backends::VULKAN);
#[cfg(target_os = "linux")]
const FALLBACK: wgpu::Backends = wgpu::Backends::GL;

pub fn run(options: &mut eframe::NativeOptions, app: &mut Option<FluffyFrameApp>) -> eframe::Result<()> {
    // An explicit backend choice is the user's own workaround; don't second-guess it. A window
    // made again keeps the setup the first one started on.
    if std::env::var_os("WGPU_BACKEND").is_some() || app.is_some() {
        return crate::run_gui(options.clone(), app, || {});
    }
    let egui_wgpu::WgpuSetup::CreateNew(mut setup) = options.wgpu_options.wgpu_setup.clone() else {
        return crate::run_gui(options.clone(), app, || {});
    };
    if let Some(backends) = FIRST {
        setup.instance_descriptor.backends = backends;
        options.wgpu_options.wgpu_setup = setup.clone().into();
    }

    let started = Cell::new(false);
    let result = panic::catch_unwind(AssertUnwindSafe(|| crate::run_gui(options.clone(), app, || started.set(true))));
    let first_error = match result {
        Ok(Err(eframe::Error::Wgpu(error))) if !started.get() => error.to_string(),
        Ok(result) => return result,
        Err(payload) if cfg!(windows) && !started.get() => panic_message(payload.as_ref()),
        Err(payload) => panic::resume_unwind(payload),
    };

    log::warn!("graphics initialization failed: {first_error}; retrying with {FALLBACK:?}");
    setup.instance_descriptor.backends = FALLBACK;
    options.wgpu_options.wgpu_setup = setup.into();
    crate::run_gui(options.clone(), app, || {}).inspect_err(|error| log::error!("{FALLBACK:?} fallback failed: {error}"))
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic during graphics initialization".to_owned())
}
