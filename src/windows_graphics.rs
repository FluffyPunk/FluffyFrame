//! Check that the egui shaders build before starting the Windows GUI under Wine or on Windows.

use std::cell::Cell;

use eframe::{egui_wgpu, wgpu};

pub fn run(mut options: eframe::NativeOptions) -> eframe::Result<()> {
    if std::env::var_os("WGPU_BACKEND").is_some() {
        return crate::run_gui(options, || {});
    }

    let egui_wgpu::WgpuSetup::CreateNew(mut setup) = options.wgpu_options.wgpu_setup.clone() else {
        return crate::run_gui(options, || {});
    };

    let default_error = match pollster::block_on(probe(&setup)) {
        Ok(()) => {
            let started = Cell::new(false);
            match crate::run_gui(options.clone(), || started.set(true)) {
                Err(eframe::Error::Wgpu(error)) if !started.get() => error.to_string(),
                result => return result,
            }
        }
        Err(error) => format!("{error:#}"),
    };

    log::warn!("default graphics initialization failed: {default_error}");
    setup.instance_descriptor.backends = wgpu::Backends::VULKAN;
    pollster::block_on(probe(&setup)).map_err(|error| {
        log::error!("Vulkan fallback failed: {error:#}");
        let error = anyhow::anyhow!("default graphics initialization failed: {default_error}; Vulkan fallback failed: {error:#}");
        eframe::Error::AppCreation(error.into())
    })?;
    log::info!("using Vulkan graphics fallback");
    options.wgpu_options.wgpu_setup = setup.into();
    crate::run_gui(options, || {})
}

async fn probe(setup: &egui_wgpu::WgpuSetupCreateNew) -> anyhow::Result<()> {
    let instance = egui_wgpu::WgpuSetup::CreateNew(setup.clone())
        .new_instance()
        .await;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: setup.power_preference,
            ..Default::default()
        })
        .await?;
    let (device, _queue) = adapter
        .request_device(&(setup.device_descriptor)(&adapter))
        .await?;

    // FXC under Wine can open a DX12 device and still fail when compiling the egui shaders.
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let _renderer = egui_wgpu::Renderer::new(
        &device,
        wgpu::TextureFormat::Bgra8Unorm,
        egui_wgpu::RendererOptions::default(),
    );
    let out_of_memory = out_of_memory.pop().await;
    let validation = validation.pop().await;
    let internal = internal.pop().await;
    if let Some(error) = internal.or(validation).or(out_of_memory) {
        let backend = adapter.get_info().backend;
        anyhow::bail!("{backend:?} egui render pipeline: {error}");
    }
    Ok(())
}
