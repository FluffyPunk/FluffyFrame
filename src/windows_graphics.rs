//! Retry the Windows GUI on Vulkan when the default graphics setup fails to start.
//!
//! Under Wine, FXC can open a DX12 device and then fail to compile the egui shaders. wgpu reports
//! that as an uncaptured error, and its default handler panics instead of returning one, so a panic
//! counts as a failed start just like an `eframe::Error::Wgpu`, as long as the app was not created
//! yet. Vulkan is tried only after the real start fails, so a working setup starts once, with
//! eframe's own adapter choice for the window's surface. winit on Windows resets its event loop
//! before re-raising a panic, and eframe keeps that loop (`run_and_return`), so the retry can reuse it.

use std::{
    any::Any,
    cell::Cell,
    panic::{self, AssertUnwindSafe},
};

use eframe::{egui_wgpu, wgpu};

pub fn run(mut options: eframe::NativeOptions) -> eframe::Result<()> {
    // An explicit backend choice is the user's own workaround; don't second-guess it.
    if std::env::var_os("WGPU_BACKEND").is_some() {
        return crate::run_gui(options, || {});
    }
    let egui_wgpu::WgpuSetup::CreateNew(mut setup) = options.wgpu_options.wgpu_setup.clone() else {
        return crate::run_gui(options, || {});
    };

    let started = Cell::new(false);
    let result = panic::catch_unwind(AssertUnwindSafe(|| crate::run_gui(options.clone(), || started.set(true))));
    if started.get() {
        return result.unwrap_or_else(|payload| panic::resume_unwind(payload));
    }
    let default_error = match result {
        Ok(Err(eframe::Error::Wgpu(error))) => error.to_string(),
        Ok(result) => return result,
        Err(payload) => panic_message(payload.as_ref()),
    };

    log::warn!("default graphics initialization failed: {default_error}; retrying with Vulkan");
    setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
    options.wgpu_options.wgpu_setup = setup.into();
    crate::run_gui(options, || {}).inspect_err(|error| log::error!("Vulkan fallback failed: {error}"))
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic during graphics initialization".to_owned())
}
