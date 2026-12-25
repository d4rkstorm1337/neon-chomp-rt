//! Moteur de rendu Vulkan à ray tracing matériel (VK_KHR_acceleration_structure,
//! VK_KHR_ray_tracing_pipeline, VK_KHR_ray_tracing_position_fetch) :
//! pipeline RT → bloom HDR → post-traitement → FXAA + interface 2D.
//! Le même moteur fonctionne dans une fenêtre (swapchain) ou hors écran
//! (benchmarks 1080p → 8K, capture PNG).

pub mod vk_util;

use crate::asset::{self, AssetMesh, GeometryData};
use crate::cracktro::CracktroParams;
use crate::game::SceneData;
use crate::quality::{QualityPreset, QualitySettings};
use crate::ui::{UiBuilder, UiVertex, ATLAS_H, ATLAS_W};
use ash::vk;
use ash::vk::Handle;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::ffi::{c_char, CStr};
use std::mem::size_of;
use std::sync::Arc;
use std::time::Instant;
use vk_util::*;
use winit::window::Window;

const MAX_FRAMES: usize = 2;
const MAX_TLAS_INSTANCES: usize = 512;
const MAX_UI_VERTS: usize = 131072;
const SCENE_UBO_SIZE: u64 = 352;

// Index des BLAS dans le tableau `blas`.
const BLAS_STATIC: usize = 0;
const BLAS_PAC_BASE: usize = 1;
const BLAS_GHOST: usize = 7;
const BLAS_FRUIT_BASE: usize = 8;
const BLAS_SPHERE: usize = 12;

const SPV_RT_RGEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rt.rgen.spv"));
const SPV_MISS_SKY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/miss_sky.rmiss.spv"));
const SPV_MISS_SHADOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/miss_shadow.rmiss.spv"));
const SPV_HIT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hit.rchit.spv"));
const SPV_BLOOM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bloom.comp.spv"));
const SPV_POST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/post.comp.spv"));
const SPV_FULLSCREEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fullscreen.vert.spv"));
const SPV_FXAA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fxaa.frag.spv"));
const SPV_UI_VERT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ui.vert.spv"));
const SPV_UI_FRAG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ui.frag.spv"));
const SPV_CRACKTRO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cracktro.frag.spv"));

// ----------------------------------------------------------------------------
// Structures de données uniformes (miroir exact des shaders)
// ----------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SceneUbo {
    cam_pos: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_fwd: [f32; 4],
    resolution: [f32; 4],
    params: [f32; 4],
    light_dir: [f32; 4],
    light_col: [f32; 4],
    point_pos: [[f32; 4]; 4],
    point_col: [[f32; 4]; 4],
    ghost_col: [[f32; 4]; 4],
    game: [f32; 4],
    misc: [f32; 4],
}
const _: () = assert!(size_of::<SceneUbo>() == SCENE_UBO_SIZE as usize);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomPush {
    mode: i32,
    threshold: f32,
    spread: f32,
    knee: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostPush {
    exposure: f32,
    bloom_strength: f32,
    threshold: f32,
    bloom_quarter: f32,
    hdr_size: [f32; 2],
    upscale: f32,
    aberration: f32,
    time: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FxaaPush {
    inv_res: [f32; 2],
    enabled: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct UiPush {
    screen: [f32; 2],
    ui_scale: f32,
    time: f32,
}

// ----------------------------------------------------------------------------
// Ressources
// ----------------------------------------------------------------------------
struct BlasEntry {
    buffer: BufferRes,
    handle: vk::AccelerationStructureKHR,
    address: u64,
}

struct TlasSlot {
    buffer: BufferRes,
    scratch: BufferRes,
    scratch_addr: u64,
    instances: BufferRes,
    instances_ptr: *mut vk::AccelerationStructureInstanceKHR,
    handle: vk::AccelerationStructureKHR,
    #[allow(dead_code)]
    capacity: usize,
}

struct RenderTargets {
    hdr: ImageRes,
    half_a: ImageRes,
    half_b: ImageRes,
    quarter_a: ImageRes,
    quarter_b: ImageRes,
    ldr: ImageRes,
    #[allow(dead_code)]
    render_size: (u32, u32),
}

impl RenderTargets {
    unsafe fn destroy(&self, device: &ash::Device) {
        self.hdr.destroy(device);
        self.half_a.destroy(device);
        self.half_b.destroy(device);
        self.quarter_a.destroy(device);
        self.quarter_b.destroy(device);
        self.ldr.destroy(device);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawKind {
    Presented,
    Headless,
    Skipped,
}

pub struct Renderer {
    _entry: ash::Entry,
    instance: ash::Instance,
    surface_loader: ash::khr::surface::Instance,
    surface: Option<vk::SurfaceKHR>,
    swapchain_loader: ash::khr::swapchain::Device,
    device: ash::Device,
    accel_loader: ash::khr::acceleration_structure::Device,
    rt_loader: ash::khr::ray_tracing_pipeline::Device,
    physical_device: vk::PhysicalDevice,
    queue_family: u32,
    queue: vk::Queue,
    pub device_name: String,
    window: Option<Arc<Window>>,
    headless: bool,
    vsync: bool,
    requested_size: (u32, u32),

    swapchain: Option<vk::SwapchainKHR>,
    swapchain_images: Vec<vk::Image>,
    swapchain_views: Vec<vk::ImageView>,
    swapchain_format: vk::Format,
    swapchain_image_fences: Vec<vk::Fence>,
    framebuffers: Vec<vk::Framebuffer>,
    output_extent: vk::Extent2D,
    output_format: vk::Format,
    headless_finals: Vec<ImageRes>,
    present_mode: vk::PresentModeKHR,

    render_pass: Option<vk::RenderPass>,
    fxaa_pipeline: Option<vk::Pipeline>,
    ui_pipeline: Option<vk::Pipeline>,
    cracktro_pipeline: Option<vk::Pipeline>,
    pipeline_cache: vk::PipelineCache,

    // Pipeline layouts & descripteurs
    desc_pool: vk::DescriptorPool,
    rt_dsl: vk::DescriptorSetLayout,
    rt_layout: vk::PipelineLayout,
    bloom_dsl: vk::DescriptorSetLayout,
    bloom_layout: vk::PipelineLayout,
    post_dsl: vk::DescriptorSetLayout,
    post_layout: vk::PipelineLayout,
    fxaa_dsl: vk::DescriptorSetLayout,
    fxaa_layout: vk::PipelineLayout,
    ui_dsl: vk::DescriptorSetLayout,
    ui_layout: vk::PipelineLayout,
    cracktro_layout: vk::PipelineLayout,
    bloom_pipeline: vk::Pipeline,
    post_pipeline: vk::Pipeline,
    rt_pipeline: vk::Pipeline,
    sampler_linear: vk::Sampler,

    rt_ds: [vk::DescriptorSet; MAX_FRAMES],
    bloom_ds: [[vk::DescriptorSet; 6]; MAX_FRAMES],
    post_ds: [vk::DescriptorSet; MAX_FRAMES],
    fxaa_ds: [vk::DescriptorSet; MAX_FRAMES],
    ui_ds: vk::DescriptorSet,

    // SBT
    sbt_buffer: BufferRes,
    sbt_raygen: vk::StridedDeviceAddressRegionKHR,
    sbt_miss: vk::StridedDeviceAddressRegionKHR,
    sbt_hit: vk::StridedDeviceAddressRegionKHR,
    sbt_callable: vk::StridedDeviceAddressRegionKHR,

    // Accélération
    blas: Vec<BlasEntry>,
    tlas: Vec<TlasSlot>,
    rt_props: vk::PhysicalDeviceRayTracingPipelinePropertiesKHR<'static>,
    accel_props: vk::PhysicalDeviceAccelerationStructurePropertiesKHR<'static>,

    // Ressources par frame
    command_pool: vk::CommandPool,
    command_buffers: [vk::CommandBuffer; MAX_FRAMES],
    image_available: [vk::Semaphore; MAX_FRAMES],
    render_finished: Vec<vk::Semaphore>,
    in_flight_fences: [vk::Fence; MAX_FRAMES],
    ubo_buffers: Vec<BufferRes>,
    ubo_ptrs: Vec<*mut SceneUbo>,
    ui_vbuffers: Vec<BufferRes>,
    ui_vptrs: Vec<*mut UiVertex>,
    targets: Vec<RenderTargets>,
    current_frame: usize,
    rendered_frames: u64,
    last_instance_count: usize,

    // Police
    font_image: ImageRes,
    font_staging: BufferRes,
    font_staging_ptr: *mut u8,

    // Qualité
    pub quality: QualityPreset,
    pub settings: QualitySettings,
    scale_override: Option<f32>,
    render_size: (u32, u32),

    // Timestamps GPU
    query_pool: vk::QueryPool,
    timestamp_period_ns: f32,
    timestamps_pending: [bool; MAX_FRAMES],
    gpu_ms_sum: f64,
    gpu_ms_samples: u64,
    pub gpu_ms_last: f32,
    pub cpu_draw_ms_last: f32,
    start_instant: Instant,
}

// ----------------------------------------------------------------------------
// Utilitaires
// ----------------------------------------------------------------------------
fn spirv_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn align_up(v: u64, a: u64) -> u64 {
    let a = a.max(1);
    (v + a - 1) / a * a
}

fn transform_matrix(m: Mat4) -> vk::TransformMatrixKHR {
    let c = m.to_cols_array_2d();
    vk::TransformMatrixKHR {
        matrix: [
            c[0][0], c[1][0], c[2][0], c[3][0],
            c[0][1], c[1][1], c[2][1], c[3][1],
            c[0][2], c[1][2], c[2][2], c[3][2],
        ],
    }
}

fn trs_matrix(pos: Vec3, yaw: f32, scale: f32) -> vk::TransformMatrixKHR {
    transform_matrix(Mat4::from_scale_rotation_translation(
        Vec3::splat(scale),
        Quat::from_rotation_y(yaw),
        pos,
    ))
}

// ----------------------------------------------------------------------------
// Implémentation
// ----------------------------------------------------------------------------
impl Renderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        window: Option<Arc<Window>>,
        requested_width: u32,
        requested_height: u32,
        headless: bool,
        vsync: bool,
        quality: QualityPreset,
        scale_override: Option<f32>,
    ) -> Result<Self, String> {
        unsafe {
            let entry = ash::Entry::load().map_err(|e| format!("chargement de Vulkan impossible : {e:?}"))?;
            let (display_handle, window_handle, surface_exts) = if let Some(w) = &window {
                let d = w.display_handle().map_err(|e| format!("display handle : {e}"))?.as_raw();
                let wh = w.window_handle().map_err(|e| format!("window handle : {e}"))?.as_raw();
                let exts = ash_window::enumerate_required_extensions(d)
                    .map_err(|e| vk_err("enumerate_required_extensions", e))?
                    .to_vec();
                (Some(d), Some(wh), exts)
            } else {
                (None, None, Vec::new())
            };

            let app_name = CStr::from_bytes_with_nul_unchecked(b"Neon Chomp RT\0");
            let engine_name = CStr::from_bytes_with_nul_unchecked(b"NeonChompVulkanRT\0");
            let app_info = vk::ApplicationInfo::default()
                .application_name(app_name)
                .application_version(vk::make_api_version(0, 1, 0, 0))
                .engine_name(engine_name)
                .engine_version(vk::make_api_version(0, 1, 0, 0))
                .api_version(vk::make_api_version(0, 1, 3, 0));
            let inst_info = vk::InstanceCreateInfo::default()
                .application_info(&app_info)
                .enabled_extension_names(&surface_exts);
            let instance = entry
                .create_instance(&inst_info, None)
                .map_err(|e| vk_err("vkCreateInstance", e))?;

            let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
            let surface = if let (Some(d), Some(wh)) = (display_handle, window_handle) {
                Some(
                    ash_window::create_surface(&entry, &instance, d, wh, None)
                        .map_err(|e| vk_err("vkCreateSurfaceKHR", e))?,
                )
            } else {
                None
            };

            // ---- Sélection du GPU ----
            let physical_devices = instance
                .enumerate_physical_devices()
                .map_err(|e| vk_err("vkEnumeratePhysicalDevices", e))?;
            let mut required_device_exts: Vec<&CStr> = vec![
                ash::khr::acceleration_structure::NAME,
                ash::khr::ray_tracing_pipeline::NAME,
                ash::khr::deferred_host_operations::NAME,
                ash::khr::ray_tracing_position_fetch::NAME,
            ];
            if surface.is_some() {
                required_device_exts.insert(0, ash::khr::swapchain::NAME);
            }
            let mut chosen: Option<(vk::PhysicalDevice, u32, String, u32)> = None;
            for pd in physical_devices {
                let exts = instance
                    .enumerate_device_extension_properties(pd)
                    .map_err(|e| vk_err("enumerate_device_extension_properties", e))?;
                let exts_raw: Vec<*const c_char> = exts.iter().map(|e| e.extension_name.as_ptr()).collect();
                let mut ok = true;
                for req in &required_device_exts {
                    if !raw_ext_names_contains(&exts, req) {
                        ok = false;
                        break;
                    }
                }
                if let Some(s) = surface {
                    let _ = s;
                    if !raw_ext_names_contains(&exts, ash::khr::swapchain::NAME) {
                        ok = false;
                    }
                }
                let _ = exts_raw;
                if !ok {
                    continue;
                }
                // Files d'attente
                let families = instance.get_physical_device_queue_family_properties(pd);
                let mut qf = None;
                for (i, fam) in families.iter().enumerate() {
                    let flags = fam.queue_flags;
                    let gfx = flags.contains(vk::QueueFlags::GRAPHICS) && flags.contains(vk::QueueFlags::COMPUTE);
                    if !gfx {
                        continue;
                    }
                    let present = if let Some(s) = surface {
                        surface_loader
                            .get_physical_device_surface_support(pd, i as u32, s)
                            .unwrap_or(false)
                    } else {
                        true
                    };
                    if present {
                        qf = Some(i as u32);
                        break;
                    }
                }
                let Some(queue_family) = qf else { continue };

                // Fonctionnalités requises
                let mut f_bda = vk::PhysicalDeviceBufferDeviceAddressFeatures::default();
                let mut f_acc = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
                let mut f_rt = vk::PhysicalDeviceRayTracingPipelineFeaturesKHR::default();
                let mut f_pos = vk::PhysicalDeviceRayTracingPositionFetchFeaturesKHR::default();
                let mut f2 = vk::PhysicalDeviceFeatures2::default()
                    .push_next(&mut f_bda)
                    .push_next(&mut f_acc)
                    .push_next(&mut f_rt)
                    .push_next(&mut f_pos);
                instance.get_physical_device_features2(pd, &mut f2);
                if f_bda.buffer_device_address == vk::FALSE
                    || f_acc.acceleration_structure == vk::FALSE
                    || f_rt.ray_tracing_pipeline == vk::FALSE
                    || f_pos.ray_tracing_position_fetch == vk::FALSE
                {
                    continue;
                }
                let props = instance.get_physical_device_properties(pd);
                let name = CStr::from_ptr(props.device_name.as_ptr()).to_string_lossy().into_owned();
                let score = if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU { 2 } else { 1 };
                if chosen.as_ref().map(|c| score > c.3).unwrap_or(true) {
                    chosen = Some((pd, queue_family, name, score));
                }
            }
            let Some((physical_device, queue_family, device_name, _score)) = chosen else {
                return Err(
                    "aucun GPU Vulkan compatible ray tracing (VK_KHR_ray_tracing_pipeline + position fetch) trouvé"
                        .to_string(),
                );
            };

            let props = instance.get_physical_device_properties(physical_device);
            let timestamp_period_ns = props.limits.timestamp_period;
            let mut rt_props = vk::PhysicalDeviceRayTracingPipelinePropertiesKHR::default();
            let mut accel_props = vk::PhysicalDeviceAccelerationStructurePropertiesKHR::default();
            let mut p2 = vk::PhysicalDeviceProperties2::default()
                .push_next(&mut rt_props)
                .push_next(&mut accel_props);
            instance.get_physical_device_properties2(physical_device, &mut p2);

            // ---- Création du device logique ----
            let priorities = [1.0f32];
            let queue_info = vk::DeviceQueueCreateInfo::default()
                .queue_family_index(queue_family)
                .queue_priorities(&priorities);
            let device_exts: Vec<*const c_char> = required_device_exts.iter().map(|c| c.as_ptr()).collect();
            let mut g_bda = vk::PhysicalDeviceBufferDeviceAddressFeatures::default().buffer_device_address(true);
            let mut g_acc = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default().acceleration_structure(true);
            let mut g_rt = vk::PhysicalDeviceRayTracingPipelineFeaturesKHR::default().ray_tracing_pipeline(true);
            let mut g_pos = vk::PhysicalDeviceRayTracingPositionFetchFeaturesKHR::default().ray_tracing_position_fetch(true);
            let mut g_f2 = vk::PhysicalDeviceFeatures2::default()
                .push_next(&mut g_bda)
                .push_next(&mut g_acc)
                .push_next(&mut g_rt)
                .push_next(&mut g_pos);
            let dev_info = vk::DeviceCreateInfo::default()
                .queue_create_infos(std::slice::from_ref(&queue_info))
                .enabled_extension_names(&device_exts)
                .push_next(&mut g_f2);
            let device = instance
                .create_device(physical_device, &dev_info, None)
                .map_err(|e| vk_err("vkCreateDevice", e))?;
            let queue = device.get_device_queue(queue_family, 0);
            let swapchain_loader = ash::khr::swapchain::Device::new(&instance, &device);
            let accel_loader = ash::khr::acceleration_structure::Device::new(&instance, &device);
            let rt_loader = ash::khr::ray_tracing_pipeline::Device::new(&instance, &device);

            // ---- Pool de commandes / synchronisation ----
            let pool_info = vk::CommandPoolCreateInfo::default()
                .queue_family_index(queue_family)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            let command_pool = device.create_command_pool(&pool_info, None).map_err(|e| vk_err("create_command_pool", e))?;
            let cmd_alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(MAX_FRAMES as u32 + 1);
            let cmds = device
                .allocate_command_buffers(&cmd_alloc)
                .map_err(|e| vk_err("allocate_command_buffers", e))?;
            let command_buffers = [cmds[0], cmds[1]];
            let _upload_cmd = cmds[2];

            let sem_info = vk::SemaphoreCreateInfo::default();
            let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
            let mut image_available = [vk::Semaphore::null(); MAX_FRAMES];
            let mut in_flight_fences = [vk::Fence::null(); MAX_FRAMES];
            for i in 0..MAX_FRAMES {
                image_available[i] = device.create_semaphore(&sem_info, None).map_err(|e| vk_err("create_semaphore", e))?;
                in_flight_fences[i] = device.create_fence(&fence_info, None).map_err(|e| vk_err("create_fence", e))?;
            }

            let query_pool = device
                .create_query_pool(
                    &vk::QueryPoolCreateInfo::default()
                        .query_type(vk::QueryType::TIMESTAMP)
                        .query_count((MAX_FRAMES * 2) as u32),
                    None,
                )
                .map_err(|e| vk_err("create_query_pool", e))?;

            let sampler_linear = create_linear_sampler(&device)?;

            let start_instant = Instant::now();
            let _ = start_instant;
            let mut r = Renderer {
                _entry: entry,
                instance,
                surface_loader,
                surface,
                swapchain_loader,
                device,
                accel_loader,
                rt_loader,
                physical_device,
                queue_family,
                queue,
                device_name,
                window,
                headless,
                vsync,
                requested_size: (requested_width.max(16), requested_height.max(16)),
                swapchain: None,
                swapchain_images: Vec::new(),
                swapchain_views: Vec::new(),
                swapchain_format: vk::Format::B8G8R8A8_UNORM,
                swapchain_image_fences: Vec::new(),
                framebuffers: Vec::new(),
                output_extent: vk::Extent2D { width: requested_width.max(16), height: requested_height.max(16) },
                output_format: vk::Format::B8G8R8A8_UNORM,
                headless_finals: Vec::new(),
                present_mode: vk::PresentModeKHR::FIFO,
                render_pass: None,
                fxaa_pipeline: None,
                ui_pipeline: None,
                cracktro_pipeline: None,
                pipeline_cache: vk::PipelineCache::null(),
                desc_pool: vk::DescriptorPool::null(),
                rt_dsl: vk::DescriptorSetLayout::null(),
                rt_layout: vk::PipelineLayout::null(),
                bloom_dsl: vk::DescriptorSetLayout::null(),
                bloom_layout: vk::PipelineLayout::null(),
                post_dsl: vk::DescriptorSetLayout::null(),
                post_layout: vk::PipelineLayout::null(),
                fxaa_dsl: vk::DescriptorSetLayout::null(),
                fxaa_layout: vk::PipelineLayout::null(),
                ui_dsl: vk::DescriptorSetLayout::null(),
                ui_layout: vk::PipelineLayout::null(),
                cracktro_layout: vk::PipelineLayout::null(),
                bloom_pipeline: vk::Pipeline::null(),
                post_pipeline: vk::Pipeline::null(),
                rt_pipeline: vk::Pipeline::null(),
                sampler_linear,
                rt_ds: [vk::DescriptorSet::null(); MAX_FRAMES],
                bloom_ds: [[vk::DescriptorSet::null(); 6]; MAX_FRAMES],
                post_ds: [vk::DescriptorSet::null(); MAX_FRAMES],
                fxaa_ds: [vk::DescriptorSet::null(); MAX_FRAMES],
                ui_ds: vk::DescriptorSet::null(),
                sbt_buffer: BufferRes { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), size: 0 },
                sbt_raygen: vk::StridedDeviceAddressRegionKHR::default(),
                sbt_miss: vk::StridedDeviceAddressRegionKHR::default(),
                sbt_hit: vk::StridedDeviceAddressRegionKHR::default(),
                sbt_callable: vk::StridedDeviceAddressRegionKHR::default(),
                blas: Vec::new(),
                tlas: Vec::new(),
                rt_props,
                accel_props,
                command_pool,
                command_buffers,
                image_available,
                render_finished: Vec::new(),
                in_flight_fences,
                ubo_buffers: Vec::new(),
                ubo_ptrs: Vec::new(),
                ui_vbuffers: Vec::new(),
                ui_vptrs: Vec::new(),
                targets: Vec::new(),
                current_frame: 0,
                rendered_frames: 0,
                last_instance_count: 0,
                font_image: ImageRes {
                    image: vk::Image::null(),
                    memory: vk::DeviceMemory::null(),
                    view: vk::ImageView::null(),
                    width: 0,
                    height: 0,
                    format: vk::Format::UNDEFINED,
                },
                font_staging: BufferRes { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), size: 0 },
                font_staging_ptr: std::ptr::null_mut(),
                quality,
                settings: quality.params(1.0, scale_override),
                scale_override,
                render_size: (0, 0),
                query_pool,
                timestamp_period_ns,
                timestamps_pending: [false; MAX_FRAMES],
                gpu_ms_sum: 0.0,
                gpu_ms_samples: 0,
                gpu_ms_last: 0.0,
                cpu_draw_ms_last: 0.0,
                start_instant,
            };
            r.rt_props = rt_props;
            r.accel_props = accel_props;
            r.init_all()?;
            Ok(r)
        }
    }

    unsafe fn init_all(&mut self) -> Result<(), String> {
        // Cache de pipelines
        let cache_info = vk::PipelineCacheCreateInfo::default();
        self.pipeline_cache = self
            .device
            .create_pipeline_cache(&cache_info, None)
            .map_err(|e| vk_err("create_pipeline_cache", e))?;

        // Sortie : swapchain ou cible hors écran
        if self.headless {
            self.output_extent = vk::Extent2D {
                width: self.requested_size.0,
                height: self.requested_size.1,
            };
            self.output_format = vk::Format::B8G8R8A8_UNORM;
        } else {
            self.create_swapchain_objects()?;
        }

        self.create_pipeline_layouts()?;
        self.create_descriptor_pool()?;
        self.create_rt_pipeline_and_sbt()?;
        self.create_compute_pipelines()?;
        self.create_font_resources()?;
        self.create_render_pass_and_graphics_pipelines()?;
        self.create_frame_resources()?;
        self.create_acceleration_structures()?;
        self.create_render_targets_and_descriptors()?;
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Swapchain & sortie
    // ------------------------------------------------------------------------
    unsafe fn create_swapchain_objects(&mut self) -> Result<(), String> {
        let surface = self.surface.ok_or("surface absente")?;
        let window = self.window.clone().ok_or("fenêtre absente")?;
        let caps = self
            .surface_loader
            .get_physical_device_surface_capabilities(self.physical_device, surface)
            .map_err(|e| vk_err("surface_capabilities", e))?;
        let formats = self
            .surface_loader
            .get_physical_device_surface_formats(self.physical_device, surface)
            .map_err(|e| vk_err("surface_formats", e))?;
        let modes = self
            .surface_loader
            .get_physical_device_surface_present_modes(self.physical_device, surface)
            .map_err(|e| vk_err("surface_present_modes", e))?;

        let score_format = |f: vk::SurfaceFormatKHR| -> i32 {
            if f.color_space != vk::ColorSpaceKHR::SRGB_NONLINEAR {
                return 0;
            }
            match f.format {
                vk::Format::B8G8R8A8_UNORM => 3,
                vk::Format::R8G8B8A8_UNORM => 2,
                vk::Format::A2B10G10R10_UNORM_PACK32 => 1,
                _ => 0,
            }
        };
        let chosen_format = formats
            .iter()
            .copied()
            .max_by_key(|f| score_format(*f))
            .ok_or("aucun format de surface")?;
        let output_format = if score_format(chosen_format) > 0 {
            chosen_format.format
        } else {
            // Repli : on privilégie un format UNORM pour éviter le double gamma.
            formats
                .iter()
                .copied()
                .find(|f| matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM))
                .map(|f| f.format)
                .unwrap_or(chosen_format.format)
        };
        let color_space = formats
            .iter()
            .copied()
            .find(|f| f.format == output_format)
            .map(|f| f.color_space)
            .unwrap_or(chosen_format.color_space);

        let inner = window.inner_size();
        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            vk::Extent2D {
                width: inner
                    .width
                    .clamp(caps.min_image_extent.width, caps.max_image_extent.width)
                    .max(1),
                height: inner
                    .height
                    .clamp(caps.min_image_extent.height, caps.max_image_extent.height)
                    .max(1),
            }
        };
        if extent.width == 0 || extent.height == 0 {
            return Err("fenêtre minimisée".to_string());
        }
        let mut image_count = caps.min_image_count + 1;
        if caps.max_image_count > 0 {
            image_count = image_count.min(caps.max_image_count);
        }
        image_count = image_count.max(2);
        let present_mode = if self.vsync {
            vk::PresentModeKHR::FIFO
        } else if modes.contains(&vk::PresentModeKHR::IMMEDIATE) {
            vk::PresentModeKHR::IMMEDIATE
        } else if modes.contains(&vk::PresentModeKHR::MAILBOX) {
            vk::PresentModeKHR::MAILBOX
        } else {
            vk::PresentModeKHR::FIFO
        };
        let composite = if caps.supported_composite_alpha.contains(vk::CompositeAlphaFlagsKHR::OPAQUE) {
            vk::CompositeAlphaFlagsKHR::OPAQUE
        } else if caps.supported_composite_alpha.contains(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED) {
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED
        } else if caps.supported_composite_alpha.contains(vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED) {
            vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED
        } else {
            vk::CompositeAlphaFlagsKHR::INHERIT
        };
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count(image_count)
            .image_format(output_format)
            .image_color_space(color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(caps.current_transform)
            .composite_alpha(composite)
            .present_mode(present_mode)
            .clipped(true);
        let swapchain = self
            .swapchain_loader
            .create_swapchain(&info, None)
            .map_err(|e| vk_err("create_swapchain", e))?;
        let images = self
            .swapchain_loader
            .get_swapchain_images(swapchain)
            .map_err(|e| vk_err("get_swapchain_images", e))?;
        let mut views = Vec::with_capacity(images.len());
        for img in &images {
            views.push(create_image_view(&self.device, *img, output_format, vk::ImageAspectFlags::COLOR)?);
        }
        self.swapchain = Some(swapchain);
        self.swapchain_images = images;
        self.swapchain_views = views;
        self.swapchain_format = output_format;
        self.output_format = output_format;
        self.output_extent = extent;
        self.present_mode = present_mode;
        self.swapchain_image_fences = vec![vk::Fence::null(); self.swapchain_images.len()];
        let sem_info = vk::SemaphoreCreateInfo::default();
        self.render_finished.clear();
        for _ in 0..self.swapchain_images.len() {
            self.render_finished.push(
                self.device
                    .create_semaphore(&sem_info, None)
                    .map_err(|e| vk_err("create_semaphore(render_finished)", e))?,
            );
        }
        Ok(())
    }

    unsafe fn destroy_swapchain_objects(&mut self) {
        for sem in self.render_finished.drain(..) {
            self.device.destroy_semaphore(sem, None);
        }
        if let Some(sc) = self.swapchain.take() {
            for v in self.swapchain_views.drain(..) {
                self.device.destroy_image_view(v, None);
            }
            self.swapchain_loader.destroy_swapchain(sc, None);
        }
        self.swapchain_images.clear();
        self.swapchain_image_fences.clear();
    }

    pub fn output_extent(&self) -> (u32, u32) {
        (self.output_extent.width, self.output_extent.height)
    }

    pub fn render_extent(&self) -> (u32, u32) {
        self.render_size
    }

    // ------------------------------------------------------------------------
    // Layouts de descripteurs & pipelines
    // ------------------------------------------------------------------------
    unsafe fn create_descriptor_pool(&mut self) -> Result<(), String> {
        if self.desc_pool != vk::DescriptorPool::null() {
            self.device.destroy_descriptor_pool(self.desc_pool, None);
        }
        let sizes = [
            vk::DescriptorPoolSize::default().ty(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR).descriptor_count(4),
            vk::DescriptorPoolSize::default().ty(vk::DescriptorType::UNIFORM_BUFFER).descriptor_count(4),
            vk::DescriptorPoolSize::default().ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER).descriptor_count(32),
            vk::DescriptorPoolSize::default().ty(vk::DescriptorType::STORAGE_IMAGE).descriptor_count(20),
        ];
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(32)
            .pool_sizes(&sizes);
        self.desc_pool = self.device.create_descriptor_pool(&info, None).map_err(|e| vk_err("create_descriptor_pool", e))?;
        Ok(())
    }

    unsafe fn create_pipeline_layouts(&mut self) -> Result<(), String> {
        let dev = &self.device;
        // --- RT : set 0 = TLAS, UBO, image HDR ---
        let rt_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::RAYGEN_KHR),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::RAYGEN_KHR | vk::ShaderStageFlags::CLOSEST_HIT_KHR | vk::ShaderStageFlags::MISS_KHR),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::RAYGEN_KHR),
        ];
        let rt_dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&rt_bindings);
        self.rt_dsl = dev.create_descriptor_set_layout(&rt_dsl_info, None).map_err(|e| vk_err("rt_dsl", e))?;
        let rt_layout_info = vk::PipelineLayoutCreateInfo::default().set_layouts(std::slice::from_ref(&self.rt_dsl));
        self.rt_layout = dev.create_pipeline_layout(&rt_layout_info, None).map_err(|e| vk_err("rt_layout", e))?;

        // --- Bloom : sampler2D + storage image ---
        let bloom_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let bloom_dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bloom_bindings);
        self.bloom_dsl = dev.create_descriptor_set_layout(&bloom_dsl_info, None).map_err(|e| vk_err("bloom_dsl", e))?;
        let pc = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(size_of::<BloomPush>() as u32)];
        let bloom_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(std::slice::from_ref(&self.bloom_dsl))
            .push_constant_ranges(&pc);
        self.bloom_layout = dev.create_pipeline_layout(&bloom_layout_info, None).map_err(|e| vk_err("bloom_layout", e))?;

        // --- Post : 3 sampler2D + storage image ---
        let post_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let post_dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&post_bindings);
        self.post_dsl = dev.create_descriptor_set_layout(&post_dsl_info, None).map_err(|e| vk_err("post_dsl", e))?;
        let pc = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(size_of::<PostPush>() as u32)];
        let post_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(std::slice::from_ref(&self.post_dsl))
            .push_constant_ranges(&pc);
        self.post_layout = dev.create_pipeline_layout(&post_layout_info, None).map_err(|e| vk_err("post_layout", e))?;

        // --- FXAA : sampler2D + push constants ---
        let fxaa_bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let fxaa_dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&fxaa_bindings);
        self.fxaa_dsl = dev.create_descriptor_set_layout(&fxaa_dsl_info, None).map_err(|e| vk_err("fxaa_dsl", e))?;
        let pc = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(size_of::<FxaaPush>() as u32)];
        let fxaa_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(std::slice::from_ref(&self.fxaa_dsl))
            .push_constant_ranges(&pc);
        self.fxaa_layout = dev.create_pipeline_layout(&fxaa_layout_info, None).map_err(|e| vk_err("fxaa_layout", e))?;

        // --- UI : atlas de police + push constants ---
        let ui_bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)];
        let ui_dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&ui_bindings);
        self.ui_dsl = dev.create_descriptor_set_layout(&ui_dsl_info, None).map_err(|e| vk_err("ui_dsl", e))?;
        let pc = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(size_of::<UiPush>() as u32)];
        let ui_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(std::slice::from_ref(&self.ui_dsl))
            .push_constant_ranges(&pc);
        self.ui_layout = dev.create_pipeline_layout(&ui_layout_info, None).map_err(|e| vk_err("ui_layout", e))?;

        // --- Cracktro : plein écran, push constants uniquement ---
        let pc = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            .offset(0)
            .size(size_of::<CracktroParams>() as u32)];
        let cracktro_layout_info = vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&pc);
        self.cracktro_layout = dev
            .create_pipeline_layout(&cracktro_layout_info, None)
            .map_err(|e| vk_err("cracktro_layout", e))?;
        Ok(())
    }

    unsafe fn create_shader_module(&self, bytes: &[u8]) -> Result<vk::ShaderModule, String> {
        let words = spirv_words(bytes);
        let info = vk::ShaderModuleCreateInfo::default().code(&words);
        self.device.create_shader_module(&info, None).map_err(|e| vk_err("create_shader_module", e))
    }

    unsafe fn create_compute_pipelines(&mut self) -> Result<(), String> {
        let dev = &self.device;
        let main_name = CStr::from_bytes_with_nul_unchecked(b"main\0");
        {
            let module = self.create_shader_module(SPV_BLOOM)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(main_name);
            let info = vk::ComputePipelineCreateInfo::default().stage(stage).layout(self.bloom_layout);
            let pipes = dev
                .create_compute_pipelines(self.pipeline_cache, &[info], None)
                .map_err(|(_, e)| vk_err("create_compute_pipelines(bloom)", e))?;
            self.bloom_pipeline = pipes[0];
            dev.destroy_shader_module(module, None);
        }
        {
            let module = self.create_shader_module(SPV_POST)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(module)
                .name(main_name);
            let info = vk::ComputePipelineCreateInfo::default().stage(stage).layout(self.post_layout);
            let pipes = dev
                .create_compute_pipelines(self.pipeline_cache, &[info], None)
                .map_err(|(_, e)| vk_err("create_compute_pipelines(post)", e))?;
            self.post_pipeline = pipes[0];
            dev.destroy_shader_module(module, None);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Pipeline de ray tracing + SBT
    // ------------------------------------------------------------------------
    unsafe fn create_rt_pipeline_and_sbt(&mut self) -> Result<(), String> {
        let dev = &self.device;
        let main_name = CStr::from_bytes_with_nul_unchecked(b"main\0");
        let m_rgen = self.create_shader_module(SPV_RT_RGEN)?;
        let m_sky = self.create_shader_module(SPV_MISS_SKY)?;
        let m_shadow = self.create_shader_module(SPV_MISS_SHADOW)?;
        let m_hit = self.create_shader_module(SPV_HIT)?;
        let stages = [
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::RAYGEN_KHR).module(m_rgen).name(main_name),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::MISS_KHR).module(m_sky).name(main_name),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::MISS_KHR).module(m_shadow).name(main_name),
            vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::CLOSEST_HIT_KHR).module(m_hit).name(main_name),
        ];
        let unused = vk::SHADER_UNUSED_KHR;
        let groups = [
            vk::RayTracingShaderGroupCreateInfoKHR::default()
                .ty(vk::RayTracingShaderGroupTypeKHR::GENERAL)
                .general_shader(0)
                .closest_hit_shader(unused)
                .any_hit_shader(unused)
                .intersection_shader(unused),
            vk::RayTracingShaderGroupCreateInfoKHR::default()
                .ty(vk::RayTracingShaderGroupTypeKHR::GENERAL)
                .general_shader(1)
                .closest_hit_shader(unused)
                .any_hit_shader(unused)
                .intersection_shader(unused),
            vk::RayTracingShaderGroupCreateInfoKHR::default()
                .ty(vk::RayTracingShaderGroupTypeKHR::GENERAL)
                .general_shader(2)
                .closest_hit_shader(unused)
                .any_hit_shader(unused)
                .intersection_shader(unused),
            vk::RayTracingShaderGroupCreateInfoKHR::default()
                .ty(vk::RayTracingShaderGroupTypeKHR::TRIANGLES_HIT_GROUP)
                .general_shader(unused)
                .closest_hit_shader(3)
                .any_hit_shader(unused)
                .intersection_shader(unused),
        ];
        let info = vk::RayTracingPipelineCreateInfoKHR::default()
            .stages(&stages)
            .groups(&groups)
            .max_pipeline_ray_recursion_depth(2)
            .layout(self.rt_layout);
        let pipelines = self
            .rt_loader
            .create_ray_tracing_pipelines(vk::DeferredOperationKHR::null(), self.pipeline_cache, &[info], None)
            .map_err(|(_, e)| vk_err("create_ray_tracing_pipelines", e))?;
        self.rt_pipeline = pipelines[0];
        for m in [m_rgen, m_sky, m_shadow, m_hit] {
            dev.destroy_shader_module(m, None);
        }

        // ----- Shader Binding Table -----
        let handle_size = self.rt_props.shader_group_handle_size as usize;
        let handle_align = self.rt_props.shader_group_handle_alignment.max(1) as usize;
        let base_align = self.rt_props.shader_group_base_alignment.max(handle_align as u32) as usize;
        let record_stride = align_up(handle_size as u64, handle_align as u64) as usize;
        let region_stride = align_up(record_stride as u64, base_align as u64) as usize;
        let handles = self
            .rt_loader
            .get_ray_tracing_shader_group_handles(self.rt_pipeline, 0, 4, 4 * handle_size)
            .map_err(|e| vk_err("get_ray_tracing_shader_group_handles", e))?;
        if handles.len() < 4 * handle_size {
            return Err("SBT : handles trop courts".to_string());
        }
        let mut sbt_data = vec![0u8; region_stride * 4];
        // Groupe 0 (raygen) à l'offset 0, miss sky à 1*region, miss shadow à 2*region, hit à 3*region.
        sbt_data[0..handle_size].copy_from_slice(&handles[0..handle_size]);
        sbt_data[region_stride..region_stride + handle_size]
            .copy_from_slice(&handles[handle_size..2 * handle_size]);
        sbt_data[2 * region_stride..2 * region_stride + handle_size]
            .copy_from_slice(&handles[2 * handle_size..3 * handle_size]);
        sbt_data[3 * region_stride..3 * region_stride + handle_size]
            .copy_from_slice(&handles[3 * handle_size..4 * handle_size]);
        let usage = vk::BufferUsageFlags::SHADER_BINDING_TABLE_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        let buf = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            sbt_data.len() as u64,
            usage,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            true,
        )?;
        let ptr = dev.map_memory(buf.memory, 0, sbt_data.len() as u64, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map_memory(sbt)", e))? as *mut u8;
        std::ptr::copy_nonoverlapping(sbt_data.as_ptr(), ptr, sbt_data.len());
        dev.unmap_memory(buf.memory);
        let sbt_addr = get_buffer_device_address(dev, buf.buffer);
        self.sbt_buffer = buf;
        self.sbt_raygen = vk::StridedDeviceAddressRegionKHR::default()
            .device_address(sbt_addr)
            .stride(region_stride as u64)
            .size(region_stride as u64);
        self.sbt_miss = vk::StridedDeviceAddressRegionKHR::default()
            .device_address(sbt_addr + region_stride as u64)
            .stride(region_stride as u64)
            .size((2 * region_stride) as u64);
        self.sbt_hit = vk::StridedDeviceAddressRegionKHR::default()
            .device_address(sbt_addr + 3 * region_stride as u64)
            .stride(region_stride as u64)
            .size(region_stride as u64);
        self.sbt_callable = vk::StridedDeviceAddressRegionKHR::default();
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Pass de rendu final + pipelines graphiques (FXAA, UI)
    // ------------------------------------------------------------------------
    unsafe fn destroy_render_pass_and_pipelines(&mut self) {
        let dev = &self.device;
        if let Some(p) = self.fxaa_pipeline.take() {
            dev.destroy_pipeline(p, None);
        }
        if let Some(p) = self.ui_pipeline.take() {
            dev.destroy_pipeline(p, None);
        }
        if let Some(p) = self.cracktro_pipeline.take() {
            dev.destroy_pipeline(p, None);
        }
        if let Some(rp) = self.render_pass.take() {
            dev.destroy_render_pass(rp, None);
        }
    }

    unsafe fn create_render_pass_and_graphics_pipelines(&mut self) -> Result<(), String> {
        let dev = &self.device;
        let final_layout = if self.headless {
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL
        } else {
            vk::ImageLayout::PRESENT_SRC_KHR
        };
        let attachment = vk::AttachmentDescription::default()
            .format(self.output_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(final_layout);
        let color_ref = vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
        let subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(std::slice::from_ref(&color_ref));
        let deps = [
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::TOP_OF_PIPE)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE),
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_stage_mask(vk::PipelineStageFlags::BOTTOM_OF_PIPE)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::empty()),
        ];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(std::slice::from_ref(&attachment))
            .subpasses(std::slice::from_ref(&subpass))
            .dependencies(&deps);
        let render_pass = dev.create_render_pass(&info, None).map_err(|e| vk_err("create_render_pass", e))?;
        self.render_pass = Some(render_pass);

        let main_name = CStr::from_bytes_with_nul_unchecked(b"main\0");
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .depth_clamp_enable(false)
            .rasterizer_discard_enable(false)
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(false)
            .line_width(1.0);
        let ia = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);

        // ----- FXAA -----
        {
            let vs = self.create_shader_module(SPV_FULLSCREEN)?;
            let fs = self.create_shader_module(SPV_FXAA)?;
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vs).name(main_name),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fs).name(main_name),
            ];
            let blend = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(false)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend_state = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let pipe_info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&viewport_state)
                .rasterization_state(&raster)
                .multisample_state(&multisample)
                .color_blend_state(&blend_state)
                .dynamic_state(&dynamic)
                .layout(self.fxaa_layout)
                .render_pass(render_pass)
                .subpass(0);
            let pipes = dev
                .create_graphics_pipelines(self.pipeline_cache, &[pipe_info], None)
                .map_err(|(_, e)| vk_err("create_graphics_pipelines(fxaa)", e))?;
            self.fxaa_pipeline = Some(pipes[0]);
            dev.destroy_shader_module(vs, None);
            dev.destroy_shader_module(fs, None);
        }

        // ----- UI -----
        {
            let vs = self.create_shader_module(SPV_UI_VERT)?;
            let fs = self.create_shader_module(SPV_UI_FRAG)?;
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vs).name(main_name),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fs).name(main_name),
            ];
            let binding = vk::VertexInputBindingDescription::default()
                .binding(0)
                .stride(size_of::<UiVertex>() as u32)
                .input_rate(vk::VertexInputRate::VERTEX);
            let attrs = [
                vk::VertexInputAttributeDescription::default().location(0).binding(0).format(vk::Format::R32G32_SFLOAT).offset(0),
                vk::VertexInputAttributeDescription::default().location(1).binding(0).format(vk::Format::R32G32_SFLOAT).offset(8),
                vk::VertexInputAttributeDescription::default().location(2).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(16),
                vk::VertexInputAttributeDescription::default().location(3).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(32),
                vk::VertexInputAttributeDescription::default().location(4).binding(0).format(vk::Format::R32G32B32A32_SFLOAT).offset(48),
            ];
            let vi = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(std::slice::from_ref(&binding))
                .vertex_attribute_descriptions(&attrs);
            let blend = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend_state = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
            let pipe_info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&viewport_state)
                .rasterization_state(&raster)
                .multisample_state(&multisample)
                .color_blend_state(&blend_state)
                .dynamic_state(&dynamic)
                .layout(self.ui_layout)
                .render_pass(render_pass)
                .subpass(0);
            let pipes = dev
                .create_graphics_pipelines(self.pipeline_cache, &[pipe_info], None)
                .map_err(|(_, e)| vk_err("create_graphics_pipelines(ui)", e))?;
            self.ui_pipeline = Some(pipes[0]);
            dev.destroy_shader_module(vs, None);
            dev.destroy_shader_module(fs, None);
        }

        // ----- Cracktro (fond procédural plein écran) -----
        {
            let vs = self.create_shader_module(SPV_FULLSCREEN)?;
            let fs = self.create_shader_module(SPV_CRACKTRO)?;
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vs).name(main_name),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fs).name(main_name),
            ];
            let blend = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(false)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend_state = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
            let vi = vk::PipelineVertexInputStateCreateInfo::default();
            let pipe_info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vi)
                .input_assembly_state(&ia)
                .viewport_state(&viewport_state)
                .rasterization_state(&raster)
                .multisample_state(&multisample)
                .color_blend_state(&blend_state)
                .dynamic_state(&dynamic)
                .layout(self.cracktro_layout)
                .render_pass(render_pass)
                .subpass(0);
            let pipes = dev
                .create_graphics_pipelines(self.pipeline_cache, &[pipe_info], None)
                .map_err(|(_, e)| vk_err("create_graphics_pipelines(cracktro)", e))?;
            self.cracktro_pipeline = Some(pipes[0]);
            dev.destroy_shader_module(vs, None);
            dev.destroy_shader_module(fs, None);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Ressources par frame (UBO, buffers UI, polices)
    // ------------------------------------------------------------------------
    unsafe fn create_frame_resources(&mut self) -> Result<(), String> {
        let dev = &self.device;
        for _ in 0..MAX_FRAMES {
            let ubo = create_buffer(
                &self.instance,
                dev,
                self.physical_device,
                SCENE_UBO_SIZE,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                false,
            )?;
            let p = dev.map_memory(ubo.memory, 0, SCENE_UBO_SIZE, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map_memory(ubo)", e))? as *mut SceneUbo;
            std::ptr::write_bytes(p as *mut u8, 0, SCENE_UBO_SIZE as usize);
            self.ubo_buffers.push(ubo);
            self.ubo_ptrs.push(p);

            let vbytes = (MAX_UI_VERTS * size_of::<UiVertex>()) as u64;
            let vb = create_buffer(
                &self.instance,
                dev,
                self.physical_device,
                vbytes,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                false,
            )?;
            let vp = dev.map_memory(vb.memory, 0, vbytes, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map_memory(ui)", e))? as *mut UiVertex;
            self.ui_vbuffers.push(vb);
            self.ui_vptrs.push(vp);
        }
        Ok(())
    }

    unsafe fn create_font_resources(&mut self) -> Result<(), String> {
        let dev = &self.device;
        self.font_image = create_image(
            &self.instance,
            dev,
            self.physical_device,
            ATLAS_W as u32,
            ATLAS_H as u32,
            vk::Format::R8_UNORM,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        )?;
        let bytes = (ATLAS_W * ATLAS_H) as u64;
        self.font_staging = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            false,
        )?;
        let p = dev.map_memory(self.font_staging.memory, 0, bytes, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map_memory(font)", e))? as *mut u8;
        std::ptr::write_bytes(p, 0, bytes as usize);
        self.font_staging_ptr = p;
        // État initial : image en SHADER_READ_ONLY_OPTIMAL (contenu zéro).
        let zeros = vec![0u8; (ATLAS_W * ATLAS_H) as usize];
        self.upload_font_atlas(&zeros)?;
        Ok(())
    }

    pub unsafe fn upload_font_atlas(&mut self, pixels: &[u8]) -> Result<(), String> {
        if pixels.len() != ATLAS_W * ATLAS_H {
            return Err("taille d'atlas de police invalide".to_string());
        }
        let dev = &self.device;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.font_staging_ptr, pixels.len());
        let cmd = self.begin_temp_command()?;
        image_barrier(
            dev,
            cmd,
            self.font_image.image,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::AccessFlags::empty(),
            vk::AccessFlags::TRANSFER_WRITE,
            vk::ImageLayout::UNDEFINED,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        );
        let region = vk::BufferImageCopy::default()
            .buffer_offset(0)
            .buffer_row_length(ATLAS_W as u32)
            .buffer_image_height(ATLAS_H as u32)
            .image_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(0)
                    .base_array_layer(0)
                    .layer_count(1),
            )
            .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
            .image_extent(vk::Extent3D { width: ATLAS_W as u32, height: ATLAS_H as u32, depth: 1 });
        dev.cmd_copy_buffer_to_image(
            cmd,
            self.font_staging.buffer,
            self.font_image.image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        image_barrier(
            dev,
            cmd,
            self.font_image.image,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::AccessFlags::TRANSFER_WRITE,
            vk::AccessFlags::SHADER_READ,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        );
        self.end_temp_command(cmd)?;
        Ok(())
    }

    unsafe fn begin_temp_command(&self) -> Result<vk::CommandBuffer, String> {
        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = self.device.allocate_command_buffers(&alloc).map_err(|e| vk_err("allocate(temp cmd)", e))?[0];
        let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        self.device.begin_command_buffer(cmd, &begin).map_err(|e| vk_err("begin(temp cmd)", e))?;
        Ok(cmd)
    }

    unsafe fn end_temp_command(&self, cmd: vk::CommandBuffer) -> Result<(), String> {
        self.device.end_command_buffer(cmd).map_err(|e| vk_err("end(temp cmd)", e))?;
        let cmd = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmd)];
        self.device.queue_submit(self.queue, &submit, vk::Fence::null()).map_err(|e| vk_err("queue_submit(temp)", e))?;
        self.device.queue_wait_idle(self.queue).map_err(|e| vk_err("queue_wait_idle(temp)", e))?;
        self.device.free_command_buffers(self.command_pool, &cmd);
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Acceleration structures
    // ------------------------------------------------------------------------
    unsafe fn build_blas_for_asset(&self, geoms: &[GeometryData]) -> Result<(BufferRes, vk::AccelerationStructureKHR, u64), String> {
        let dev = &self.device;
        let mut vbufs: Vec<BufferRes> = Vec::with_capacity(geoms.len());
        let mut prim_counts: Vec<u32> = Vec::with_capacity(geoms.len());
        let mut geo_descs: Vec<vk::AccelerationStructureGeometryKHR<'_>> = Vec::with_capacity(geoms.len());
        for g in geoms {
            let tri_count = g.triangle_count();
            if tri_count == 0 {
                return Err("géométrie vide pour BLAS".to_string());
            }
            let bytes = (g.tris.len() * 12) as u64;
            let vb = create_buffer(
                &self.instance,
                dev,
                self.physical_device,
                bytes,
                vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                    | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                true,
            )?;
            let p = dev.map_memory(vb.memory, 0, bytes, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map(blas vb)", e))? as *mut u8;
            std::ptr::copy_nonoverlapping(g.tris.as_ptr() as *const u8, p, bytes as usize);
            dev.unmap_memory(vb.memory);
            let addr = get_buffer_device_address(dev, vb.buffer);
            let tri_data = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
                .vertex_format(vk::Format::R32G32B32_SFLOAT)
                .vertex_data(vk::DeviceOrHostAddressConstKHR { device_address: addr })
                .vertex_stride(12)
                .max_vertex((g.tris.len() - 1) as u32)
                .index_type(vk::IndexType::from_raw(1_000_165_000)) // VK_INDEX_TYPE_NONE_KHR
                .index_data(vk::DeviceOrHostAddressConstKHR { device_address: 0 })
                .transform_data(vk::DeviceOrHostAddressConstKHR { device_address: 0 });
            let geometry = vk::AccelerationStructureGeometryKHR::default()
                .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
                .geometry(vk::AccelerationStructureGeometryDataKHR { triangles: tri_data })
                .flags(vk::GeometryFlagsKHR::OPAQUE);
            geo_descs.push(geometry);
            prim_counts.push(tri_count);
            vbufs.push(vb);
        }
        let build_info = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&geo_descs);
        let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
        self.accel_loader.get_acceleration_structure_build_sizes(
            vk::AccelerationStructureBuildTypeKHR::DEVICE,
            &build_info,
            &prim_counts,
            &mut sizes,
        );
        let as_buffer = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            sizes.acceleration_structure_size,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            true,
        )?;
        let as_info = vk::AccelerationStructureCreateInfoKHR::default()
            .buffer(as_buffer.buffer)
            .offset(0)
            .size(sizes.acceleration_structure_size)
            .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL);
        let handle = self
            .accel_loader
            .create_acceleration_structure(&as_info, None)
            .map_err(|e| vk_err("create_acceleration_structure(blas)", e))?;

        let align = self.accel_props.min_acceleration_structure_scratch_offset_alignment.max(1) as u64;
        let scratch = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            sizes.build_scratch_size + align,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            true,
        )?;
        let scratch_addr = align_up(get_buffer_device_address(dev, scratch.buffer), align);
        let build_info = build_info
            .dst_acceleration_structure(handle)
            .scratch_data(vk::DeviceOrHostAddressKHR { device_address: scratch_addr });
        let ranges: Vec<vk::AccelerationStructureBuildRangeInfoKHR> = prim_counts
            .iter()
            .map(|c| {
                vk::AccelerationStructureBuildRangeInfoKHR::default()
                    .primitive_count(*c)
                    .primitive_offset(0)
                    .first_vertex(0)
                    .transform_offset(0)
            })
            .collect();
        let range_slices: Vec<&[vk::AccelerationStructureBuildRangeInfoKHR]> = vec![ranges.as_slice()];
        let cmd = self.begin_temp_command()?;
        self.accel_loader.cmd_build_acceleration_structures(cmd, &[build_info], &range_slices);
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
            .dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR);
        dev.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
            vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR | vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
            vk::DependencyFlags::empty(),
            &[barrier],
            &[],
            &[],
        );
        self.end_temp_command(cmd)?;
        scratch.destroy(dev);
        for vb in vbufs {
            vb.destroy(dev);
        }
        let addr_info = vk::AccelerationStructureDeviceAddressInfoKHR::default().acceleration_structure(handle);
        let address = self.accel_loader.get_acceleration_structure_device_address(&addr_info);
        Ok((as_buffer, handle, address))
    }

    unsafe fn create_tlas_slot(&self) -> Result<TlasSlot, String> {
        let dev = &self.device;
        let capacity = MAX_TLAS_INSTANCES;
        let inst_bytes = (capacity * size_of::<vk::AccelerationStructureInstanceKHR>()) as u64;
        let instances = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            inst_bytes,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            true,
        )?;
        let instances_ptr = dev
            .map_memory(instances.memory, 0, inst_bytes, vk::MemoryMapFlags::empty())
            .map_err(|e| vk_err("map(tlas instances)", e))? as *mut vk::AccelerationStructureInstanceKHR;
        let inst_addr = get_buffer_device_address(dev, instances.buffer);
        let instances_data = vk::AccelerationStructureGeometryInstancesDataKHR::default()
            .array_of_pointers(false)
            .data(vk::DeviceOrHostAddressConstKHR { device_address: inst_addr });
        let geometry = vk::AccelerationStructureGeometryKHR::default()
            .geometry_type(vk::GeometryTypeKHR::INSTANCES)
            .geometry(vk::AccelerationStructureGeometryDataKHR { instances: instances_data })
            .flags(vk::GeometryFlagsKHR::OPAQUE);
        let build_info = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(std::slice::from_ref(&geometry));
        let counts = [capacity as u32];
        let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
        self.accel_loader.get_acceleration_structure_build_sizes(
            vk::AccelerationStructureBuildTypeKHR::DEVICE,
            &build_info,
            &counts,
            &mut sizes,
        );
        let as_buffer = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            sizes.acceleration_structure_size,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            true,
        )?;
        let handle = self
            .accel_loader
            .create_acceleration_structure(
                &vk::AccelerationStructureCreateInfoKHR::default()
                    .buffer(as_buffer.buffer)
                    .offset(0)
                    .size(sizes.acceleration_structure_size)
                    .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL),
                None,
            )
            .map_err(|e| vk_err("create_acceleration_structure(tlas)", e))?;
        let align = self.accel_props.min_acceleration_structure_scratch_offset_alignment.max(1) as u64;
        let scratch = create_buffer(
            &self.instance,
            dev,
            self.physical_device,
            sizes.build_scratch_size + align,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
            true,
        )?;
        let scratch_addr = align_up(get_buffer_device_address(dev, scratch.buffer), align);
        Ok(TlasSlot {
            buffer: as_buffer,
            scratch,
            scratch_addr,
            instances,
            instances_ptr,
            handle,
            capacity,
        })
    }

    unsafe fn create_acceleration_structures(&mut self) -> Result<(), String> {
        let assets = asset::load_assets();
        let push_asset = |this: &mut Self, mesh: &AssetMesh| -> Result<(), String> {
            let (buffer, handle, address) = this.build_blas_for_asset(&mesh.geoms)?;
            this.blas.push(BlasEntry { buffer, handle, address });
            Ok(())
        };
        push_asset(self, &assets.static_mesh)?;
        for pac in &assets.pacman {
            push_asset(self, pac)?;
        }
        push_asset(self, &assets.ghost)?;
        for f in &assets.fruits {
            push_asset(self, f)?;
        }
        let sphere = asset::unit_sphere_geometry(12, 20);
        let (buffer, handle, address) = self.build_blas_for_asset(&[sphere])?;
        self.blas.push(BlasEntry { buffer, handle, address });
        debug_assert_eq!(self.blas.len(), BLAS_SPHERE + 1);

        for _ in 0..MAX_FRAMES {
            let slot = self.create_tlas_slot()?;
            self.tlas.push(slot);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Cibles de rendu & descripteurs
    // ------------------------------------------------------------------------
    unsafe fn destroy_render_targets(&mut self) {
        let dev = &self.device;
        for fb in self.framebuffers.drain(..) {
            dev.destroy_framebuffer(fb, None);
        }
        for t in self.targets.drain(..) {
            t.destroy(dev);
        }
        for f in self.headless_finals.drain(..) {
            f.destroy(dev);
        }
    }

    fn compute_settings(&self) -> QualitySettings {
        let px = (self.output_extent.width as f32) * (self.output_extent.height as f32);
        self.quality.params(px.max(1.0), self.scale_override)
    }

    unsafe fn create_render_targets_and_descriptors(&mut self) -> Result<(), String> {
        // (Re)calcule les réglages pour la taille de sortie courante.
        self.settings = self.compute_settings();
        let ow = self.output_extent.width.max(16);
        let oh = self.output_extent.height.max(16);
        let (rw, rh) = self.settings.render_size(ow, oh);
        self.render_size = (rw, rh);

        // Détruit les anciennes cibles et framebuffers (les descripteurs seront réinitialisés).
        self.destroy_render_targets();

        let hdr_fmt = vk::Format::R16G16B16A16_SFLOAT;
        let ldr_fmt = vk::Format::R8G8B8A8_UNORM;
        let hw = (rw / 2).max(1);
        let hh = (rh / 2).max(1);
        let qw = (rw / 4).max(1);
        let qh = (rh / 4).max(1);
        for _ in 0..MAX_FRAMES {
            let storage_sampled = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
            let t = RenderTargets {
                hdr: create_image(&self.instance, &self.device, self.physical_device, rw, rh, hdr_fmt, storage_sampled)?,
                half_a: create_image(&self.instance, &self.device, self.physical_device, hw, hh, hdr_fmt, storage_sampled)?,
                half_b: create_image(&self.instance, &self.device, self.physical_device, hw, hh, hdr_fmt, storage_sampled)?,
                quarter_a: create_image(&self.instance, &self.device, self.physical_device, qw, qh, hdr_fmt, storage_sampled)?,
                quarter_b: create_image(&self.instance, &self.device, self.physical_device, qw, qh, hdr_fmt, storage_sampled)?,
                ldr: create_image(&self.instance, &self.device, self.physical_device, ow, oh, ldr_fmt, storage_sampled)?,
                render_size: (rw, rh),
            };
            self.targets.push(t);
        }

        // Framebuffers : swapchain ou cibles finales hors écran.
        if self.headless {
            for i in 0..MAX_FRAMES {
                let img = create_image(
                    &self.instance,
                    &self.device,
                    self.physical_device,
                    ow,
                    oh,
                    self.output_format,
                    vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                )?;
                let fb = self.create_target_framebuffer(img.view)?;
                self.headless_finals.push(img);
                self.framebuffers.push(fb);
                let _ = i;
            }
        } else {
            let rp = self.render_pass.ok_or("render pass absent")?;
            for v in &self.swapchain_views {
                let fb_info = vk::FramebufferCreateInfo::default()
                    .render_pass(rp)
                    .attachments(std::slice::from_ref(v))
                    .width(self.output_extent.width)
                    .height(self.output_extent.height)
                    .layers(1);
                let fb = self.device.create_framebuffer(&fb_info, None).map_err(|e| vk_err("create_framebuffer", e))?;
                self.framebuffers.push(fb);
            }
        }

        self.device.reset_descriptor_pool(self.desc_pool, vk::DescriptorPoolResetFlags::empty()).map_err(|e| vk_err("reset_descriptor_pool", e))?;
        self.create_all_descriptors()?;
        Ok(())
    }

    unsafe fn create_target_framebuffer(&self, view: vk::ImageView) -> Result<vk::Framebuffer, String> {
        let rp = self.render_pass.ok_or("render pass absent")?;
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(rp)
            .attachments(std::slice::from_ref(&view))
            .width(self.output_extent.width)
            .height(self.output_extent.height)
            .layers(1);
        self.device.create_framebuffer(&info, None).map_err(|e| vk_err("create_framebuffer", e))
    }

    unsafe fn alloc_ds(&self, layout: vk::DescriptorSetLayout) -> Result<vk::DescriptorSet, String> {
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.desc_pool)
            .set_layouts(std::slice::from_ref(&layout));
        Ok(self.device.allocate_descriptor_sets(&info).map_err(|e| vk_err("allocate_descriptor_sets", e))?[0])
    }

    unsafe fn write_combined(&self, set: vk::DescriptorSet, binding: u32, view: vk::ImageView, layout: vk::ImageLayout) {
        let img = vk::DescriptorImageInfo::default()
            .sampler(self.sampler_linear)
            .image_view(view)
            .image_layout(layout);
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(binding)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(std::slice::from_ref(&img));
        self.device.update_descriptor_sets(&[write], &[]);
    }

    unsafe fn write_storage(&self, set: vk::DescriptorSet, binding: u32, view: vk::ImageView) {
        let img = vk::DescriptorImageInfo::default()
            .sampler(vk::Sampler::null())
            .image_view(view)
            .image_layout(vk::ImageLayout::GENERAL);
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(binding)
            .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
            .image_info(std::slice::from_ref(&img));
        self.device.update_descriptor_sets(&[write], &[]);
    }

    unsafe fn write_ubo(&self, set: vk::DescriptorSet, binding: u32, buffer: vk::Buffer, size: u64) {
        let info = vk::DescriptorBufferInfo::default().buffer(buffer).offset(0).range(size);
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(binding)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(std::slice::from_ref(&info));
        self.device.update_descriptor_sets(&[write], &[]);
    }

    unsafe fn write_tlas(&self, set: vk::DescriptorSet, tlas: vk::AccelerationStructureKHR) {
        let mut as_info = vk::WriteDescriptorSetAccelerationStructureKHR::default()
            .acceleration_structures(std::slice::from_ref(&tlas));
        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::ACCELERATION_STRUCTURE_KHR)
            .descriptor_count(1)
            .push_next(&mut as_info);
        self.device.update_descriptor_sets(&[write], &[]);
    }

    unsafe fn create_all_descriptors(&mut self) -> Result<(), String> {
        // UI (atlas de police, layout SHADER_READ_ONLY_OPTIMAL)
        self.ui_ds = self.alloc_ds(self.ui_dsl)?;
        self.write_combined(self.ui_ds, 0, self.font_image.view, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);

        for slot in 0..MAX_FRAMES {
            // RT
            let ds = self.alloc_ds(self.rt_dsl)?;
            self.rt_ds[slot] = ds;
            self.write_tlas(ds, self.tlas[slot].handle);
            self.write_ubo(ds, 1, self.ubo_buffers[slot].buffer, SCENE_UBO_SIZE);
            self.write_storage(ds, 2, self.targets[slot].hdr.view);

            // Bloom : 6 passes
            let t = &self.targets[slot];
            let seq: [(vk::ImageView, vk::ImageView); 6] = [
                (t.hdr.view, t.half_a.view),
                (t.half_a.view, t.half_b.view),
                (t.half_b.view, t.half_a.view),
                (t.half_a.view, t.quarter_a.view),
                (t.quarter_a.view, t.quarter_b.view),
                (t.quarter_b.view, t.quarter_a.view),
            ];
            for (i, (src, dst)) in seq.iter().enumerate() {
                let bds = self.alloc_ds(self.bloom_dsl)?;
                self.bloom_ds[slot][i] = bds;
                self.write_combined(bds, 0, *src, vk::ImageLayout::GENERAL);
                self.write_storage(bds, 1, *dst);
            }

            // Post
            let pds = self.alloc_ds(self.post_dsl)?;
            self.post_ds[slot] = pds;
            self.write_combined(pds, 0, t.hdr.view, vk::ImageLayout::GENERAL);
            self.write_combined(pds, 1, t.half_a.view, vk::ImageLayout::GENERAL);
            self.write_combined(pds, 2, t.quarter_a.view, vk::ImageLayout::GENERAL);
            self.write_storage(pds, 3, t.ldr.view);

            // FXAA
            let fds = self.alloc_ds(self.fxaa_dsl)?;
            self.fxaa_ds[slot] = fds;
            self.write_combined(fds, 0, t.ldr.view, vk::ImageLayout::GENERAL);
        }
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Changements de taille / qualité / swapchain
    // ------------------------------------------------------------------------
    pub fn resize(&mut self, width: u32, height: u32) {
        if self.headless {
            self.requested_size = (width.max(16), height.max(16));
            return;
        }
        if width == 0 || height == 0 {
            return;
        }
        if let Err(e) = unsafe { self.recreate_swapchain() } {
            eprintln!("[renderer] échec de recréation de la swapchain : {e}");
        }
    }

    unsafe fn recreate_swapchain(&mut self) -> Result<(), String> {
        self.device.device_wait_idle().map_err(|e| vk_err("device_wait_idle", e))?;
        self.destroy_render_pass_and_pipelines();
        self.destroy_render_targets();
        self.destroy_swapchain_objects();
        self.create_swapchain_objects()?;
        self.create_render_pass_and_graphics_pipelines()?;
        self.create_render_targets_and_descriptors()?;
        Ok(())
    }

    pub fn set_quality(&mut self, preset: QualityPreset) {
        self.quality = preset;
        unsafe {
            if let Err(e) = self.device.device_wait_idle() {
                eprintln!("[renderer] device_wait_idle : {e:?}");
            }
            let new_settings = self.compute_settings();
            let (rw, rh) = new_settings.render_size(self.output_extent.width.max(16), self.output_extent.height.max(16));
            self.settings = new_settings;
            if (rw, rh) != self.render_size {
                // Le budget de pixels internes change : on recrée les cibles.
                if let Err(e) = self.create_render_targets_and_descriptors() {
                    eprintln!("[renderer] changement de qualité : {e}");
                }
            }
        }
    }

    pub fn quality_label(&self) -> &'static str {
        self.quality.label()
    }

    pub fn cycle_quality(&mut self) {
        let next = self.quality.next();
        self.set_quality(next);
    }

    pub fn gpu_ms_average(&self) -> f32 {
        if self.gpu_ms_samples == 0 {
            0.0
        } else {
            (self.gpu_ms_sum / self.gpu_ms_samples as f64) as f32
        }
    }

    pub fn gpu_samples(&self) -> u64 {
        self.gpu_ms_samples
    }

    pub fn reset_stats(&mut self) {
        self.gpu_ms_sum = 0.0;
        self.gpu_ms_samples = 0;
        self.start_instant = Instant::now();
    }

    pub fn elapsed_s(&self) -> f32 {
        self.start_instant.elapsed().as_secs_f32()
    }

    unsafe fn destroy_framebuffers_only(&mut self) {
        for fb in self.framebuffers.drain(..) {
            self.device.destroy_framebuffer(fb, None);
        }
    }

    // ------------------------------------------------------------------------
    // Rendu d'une frame
    // ------------------------------------------------------------------------
    pub fn draw(&mut self, scene: &SceneData, ui: Option<&UiBuilder>, time: f32) -> Result<DrawKind, String> {
        unsafe { self.draw_impl(scene, ui, time) }
    }

    unsafe fn collect_gpu_time(&mut self, slot: usize) {
        if !self.timestamps_pending[slot] {
            return;
        }
        self.timestamps_pending[slot] = false;
        let mut data = [0u64; 2];
        let res = self.device.get_query_pool_results(
            self.query_pool,
            (slot * 2) as u32,
            &mut data,
            vk::QueryResultFlags::TYPE_64,
        );
        if res.is_ok() && data[1] > data[0] {
            let ms = (data[1] - data[0]) as f64 * self.timestamp_period_ns as f64 / 1.0e6;
            self.gpu_ms_sum += ms;
            self.gpu_ms_samples += 1;
            self.gpu_ms_last = ms as f32;
        }
    }

    unsafe fn draw_impl(&mut self, scene: &SceneData, ui: Option<&UiBuilder>, time: f32) -> Result<DrawKind, String> {
        let t0 = Instant::now();
        let slot = self.current_frame;
        // Attend que cette slot soit libre et récupère ses timestamps.
        self.device
            .wait_for_fences(&[self.in_flight_fences[slot]], true, u64::MAX)
            .map_err(|e| vk_err("wait_for_fences", e))?;
        self.collect_gpu_time(slot);

        // Cible de sortie. Si la swapchain a été perdue (fenêtre en cours de
        // fermeture, recréation impossible), on saute simplement la frame au
        // lieu de faire échouer la boucle de rendu.
        if !self.headless && self.swapchain.is_none() {
            return Ok(DrawKind::Skipped);
        }
        let (target_index, image_index_opt) = if self.headless {
            (slot, None)
        } else {
            let swapchain = self.swapchain.ok_or("swapchain absente")?;
            let sem = self.image_available[slot];
            match self.swapchain_loader.acquire_next_image(swapchain, u64::MAX, sem, vk::Fence::null()) {
                Ok((idx, _sub)) => {
                    let idx = idx as usize;
                    if idx >= self.swapchain_image_fences.len() {
                        return Err("index d'image swapchain invalide".to_string());
                    }
                    let prev_fence = self.swapchain_image_fences[idx];
                    if prev_fence != vk::Fence::null() {
                        self.device
                            .wait_for_fences(&[prev_fence], true, u64::MAX)
                            .map_err(|e| vk_err("wait image fence", e))?;
                    }
                    (idx, Some(idx))
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                    let _ = self.recreate_swapchain();
                    return Ok(DrawKind::Skipped);
                }
                Err(e) => return Err(vk_err("acquire_next_image", e)),
            }
        };
        // La fence n'est réarmée qu'une fois l'image de swapchain acquise avec
        // succès : si l'acquisition échoue (fenêtre déplacée/redimensionnée →
        // OUT_OF_DATE), on recrée la swapchain et on rend la main sans avoir
        // désarmé la fence. Sinon la frame suivante attendrait indéfiniment une
        // fence jamais signalée (gel complet de l'application).
        self.device
            .reset_fences(&[self.in_flight_fences[slot]])
            .map_err(|e| vk_err("reset_fences", e))?;

        // Mise à jour des buffers hôtes de la slot
        self.update_ubo(slot, scene);
        self.write_tlas_instances(slot, scene)?;
        let ui_count = if let Some(u) = ui {
            let src = &u.vertices;
            let n = src.len().min(MAX_UI_VERTS);
            if n > 0 {
                std::ptr::copy_nonoverlapping(src.as_ptr(), self.ui_vptrs[slot], n);
            }
            n
        } else {
            0
        };
        let record_ui = ui.is_some() && ui_count > 0;

        // Enregistrement de la commande
        let cmd = self.command_buffers[slot];
        self.device
            .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
            .map_err(|e| vk_err("reset_command_buffer", e))?;
        let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        self.device.begin_command_buffer(cmd, &begin).map_err(|e| vk_err("begin_command_buffer", e))?;

        // Timestamp début
        self.device.cmd_reset_query_pool(cmd, self.query_pool, (slot * 2) as u32, 2);
        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, self.query_pool, (slot * 2) as u32);

        let t = &self.targets[slot];
        // Toutes les cibles de la slot sont entièrement réécrites : transition initiale.
        for img in [
            t.hdr.image,
            t.half_a.image,
            t.half_b.image,
            t.quarter_a.image,
            t.quarter_b.image,
            t.ldr.image,
        ] {
            image_barrier(
                &self.device,
                cmd,
                img,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR
                    | vk::PipelineStageFlags::COMPUTE_SHADER
                    | vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::SHADER_READ,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::GENERAL,
            );
        }

        // ---- Construction du TLAS de la slot ----
        {
            let slot_data = &self.tlas[slot];
            // Les écritures host sur le buffer d'instances sont rendues visibles par la soumission.
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::HOST,
                vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::HOST_WRITE)
                    .dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR)],
                &[],
                &[],
            );
            let inst_bytes = (slot_data.capacity * size_of::<vk::AccelerationStructureInstanceKHR>()) as u64;
            let inst_addr = get_buffer_device_address(&self.device, slot_data.instances.buffer);
            let _ = inst_bytes;
            let instances_data = vk::AccelerationStructureGeometryInstancesDataKHR::default()
                .array_of_pointers(false)
                .data(vk::DeviceOrHostAddressConstKHR { device_address: inst_addr });
            let geometry = vk::AccelerationStructureGeometryKHR::default()
                .geometry_type(vk::GeometryTypeKHR::INSTANCES)
                .geometry(vk::AccelerationStructureGeometryDataKHR { instances: instances_data })
                .flags(vk::GeometryFlagsKHR::OPAQUE);
            let build_info = vk::AccelerationStructureBuildGeometryInfoKHR::default()
                .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
                .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
                .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
                .dst_acceleration_structure(slot_data.handle)
                .geometries(std::slice::from_ref(&geometry))
                .scratch_data(vk::DeviceOrHostAddressKHR { device_address: slot_data.scratch_addr });
            let range = vk::AccelerationStructureBuildRangeInfoKHR::default()
                .primitive_count(scene_instance_count(scene) as u32)
                .primitive_offset(0)
                .first_vertex(0)
                .transform_offset(0);
            let ranges = [range];
            let range_slices: [&[vk::AccelerationStructureBuildRangeInfoKHR]; 1] = [&ranges];
            self.accel_loader.cmd_build_acceleration_structures(cmd, &[build_info], &range_slices);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
                vk::DependencyFlags::empty(),
                &[vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
                    .dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR)],
                &[],
                &[],
            );
        }

        // ---- Trace rays ----
        let (rw, rh) = self.render_size;
        self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::RAY_TRACING_KHR, self.rt_pipeline);
        self.device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::RAY_TRACING_KHR,
            self.rt_layout,
            0,
            &[self.rt_ds[slot]],
            &[],
        );
        self.rt_loader.cmd_trace_rays(
            cmd,
            &self.sbt_raygen,
            &self.sbt_miss,
            &self.sbt_hit,
            &self.sbt_callable,
            rw,
            rh,
            1,
        );

        // RT → compute (bloom/post)
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)],
            &[],
            &[],
        );

        // ---- Bloom ----
        let t = &self.targets[slot];
        let disp = |w: u32| w.div_ceil(8);
        self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.bloom_pipeline);
        let bloom_passes: [(i32, u32, u32, f32, f32, f32); 6] = [
            (0, t.half_a.width, t.half_a.height, 1.15, 0.0, 0.25),
            (1, t.half_b.width, t.half_b.height, 0.0, 1.0, 0.0),
            (2, t.half_a.width, t.half_a.height, 0.0, 1.0, 0.0),
            (3, t.quarter_a.width, t.quarter_a.height, 0.0, 0.0, 0.0),
            (4, t.quarter_b.width, t.quarter_b.height, 0.0, 1.0, 0.0),
            (5, t.quarter_a.width, t.quarter_a.height, 0.0, 1.0, 0.0),
        ];
        for (i, (mode, w, h, thr, spread, knee)) in bloom_passes.iter().enumerate() {
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.bloom_layout,
                0,
                &[self.bloom_ds[slot][i]],
                &[],
            );
            let push = BloomPush { mode: *mode, threshold: *thr, spread: *spread, knee: *knee };
            self.device.cmd_push_constants(
                cmd,
                self.bloom_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&push),
            );
            self.device.cmd_dispatch(cmd, disp(*w), disp(*h), 1);
            compute_barrier(&self.device, cmd);
        }

        // ---- Post-traitement HDR → LDR ----
        let ow = self.output_extent.width.max(16);
        let oh = self.output_extent.height.max(16);
        self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.post_pipeline);
        self.device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::COMPUTE, self.post_layout, 0, &[self.post_ds[slot]], &[]);
        let upscale = rw != ow || rh != oh;
        let post = PostPush {
            exposure: 0.95,
            bloom_strength: 0.38 * if self.settings.bloom { 1.0 } else { 0.0 },
            threshold: 1.15,
            bloom_quarter: self.settings.bloom_quarter,
            hdr_size: [rw as f32, rh as f32],
            upscale: if upscale { 1.0 } else { 0.0 },
            aberration: if upscale { 0.0022 } else { 0.0006 },
            time,
            pad0: 0.0,
            pad1: 0.0,
            pad2: 0.0,
        };
        self.device.cmd_push_constants(cmd, self.post_layout, vk::ShaderStageFlags::COMPUTE, 0, bytemuck::bytes_of(&post));
        self.device.cmd_dispatch(cmd, disp(ow), disp(oh), 1);
        self.device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)],
            &[],
            &[],
        );

        // ---- Passe graphique : FXAA + UI ----
        let fb_index = if let Some(idx) = image_index_opt { idx } else { target_index };
        let rp = self.render_pass.ok_or("render pass absent")?;
        let clear = [vk::ClearValue {
            color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] },
        }];
        let rp_begin = vk::RenderPassBeginInfo::default()
            .render_pass(rp)
            .framebuffer(self.framebuffers[fb_index])
            .render_area(vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D { width: ow, height: oh },
            })
            .clear_values(&clear);
        self.device.cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: ow as f32,
            height: oh as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        self.device.cmd_set_viewport(cmd, 0, &[viewport]);
        self.device.cmd_set_scissor(cmd, 0, &[vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D { width: ow, height: oh },
        }]);
        self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.fxaa_pipeline.ok_or("pipeline FXAA absent")?);
        self.device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.fxaa_layout, 0, &[self.fxaa_ds[slot]], &[]);
        let fpsh = FxaaPush {
            inv_res: [1.0 / ow as f32, 1.0 / oh as f32],
            enabled: if self.settings.fxaa && ow * oh < 40_000_000 { 1.0 } else { 0.0 },
            pad: 0.0,
        };
        self.device.cmd_push_constants(cmd, self.fxaa_layout, vk::ShaderStageFlags::FRAGMENT, 0, bytemuck::bytes_of(&fpsh));
        self.device.cmd_draw(cmd, 3, 1, 0, 0);

        if record_ui {
            let u = ui.unwrap();
            self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_pipeline.ok_or("pipeline UI absent")?);
            self.device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_layout, 0, &[self.ui_ds], &[]);
            let upush = UiPush { screen: [ow as f32, oh as f32], ui_scale: u.scale, time };
            self.device.cmd_push_constants(cmd, self.ui_layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, bytemuck::bytes_of(&upush));
            self.device.cmd_bind_vertex_buffers(cmd, 0, &[self.ui_vbuffers[slot].buffer], &[0]);
            self.device.cmd_draw(cmd, ui_count as u32, 1, 0, 0);
        }
        self.device.cmd_end_render_pass(cmd);
        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.query_pool, (slot * 2 + 1) as u32);
        self.device.end_command_buffer(cmd).map_err(|e| vk_err("end_command_buffer", e))?;

        // ---- Soumission ----
        let cmd = [cmd];
        if self.headless {
            let submit = [vk::SubmitInfo::default().command_buffers(&cmd)];
            self.device
                .queue_submit(self.queue, &submit, self.in_flight_fences[slot])
                .map_err(|e| vk_err("queue_submit(headless)", e))?;
        } else {
            let img_i = image_index_opt.unwrap();
            let wait_sem = [self.image_available[slot]];
            let wait_stage = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let signal_sem = [self.render_finished[img_i]];
            let submit = [vk::SubmitInfo::default()
                .wait_semaphores(&wait_sem)
                .wait_dst_stage_mask(&wait_stage)
                .command_buffers(&cmd)
                .signal_semaphores(&signal_sem)];
            self.device
                .queue_submit(self.queue, &submit, self.in_flight_fences[slot])
                .map_err(|e| vk_err("queue_submit", e))?;
            let swapchain = self.swapchain.ok_or("swapchain absente")?;
            let img_idx = image_index_opt.unwrap() as u32;
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&signal_sem)
                .swapchains(std::slice::from_ref(&swapchain))
                .image_indices(std::slice::from_ref(&img_idx));
            let pres = self.swapchain_loader.queue_present(self.queue, &present);
            match pres {
                Ok(_) | Err(vk::Result::SUBOPTIMAL_KHR) => {}
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.timestamps_pending[slot] = true;
                    self.current_frame = (self.current_frame + 1) % MAX_FRAMES;
                    let _ = self.recreate_swapchain();
                    return Ok(DrawKind::Presented);
                }
                Err(e) => return Err(vk_err("queue_present", e)),
            }
            self.swapchain_image_fences[img_idx as usize] = self.in_flight_fences[slot];
        }
        self.timestamps_pending[slot] = true;
        self.current_frame = (self.current_frame + 1) % MAX_FRAMES;
        self.rendered_frames += 1;
        let _ = target_index;
        self.cpu_draw_ms_last = t0.elapsed().as_secs_f32() * 1000.0;
        Ok(if self.headless { DrawKind::Headless } else { DrawKind::Presented })
    }

    /// Rend la cracktro « ABOUT » : passe graphique unique (fond procédural
    /// plein écran + overlay UI), sans ray tracing ni post-traitement.
    pub fn draw_cracktro(&mut self, params: &CracktroParams, ui: Option<&UiBuilder>) -> Result<DrawKind, String> {
        unsafe { self.draw_cracktro_impl(params, ui) }
    }

    unsafe fn draw_cracktro_impl(&mut self, params: &CracktroParams, ui: Option<&UiBuilder>) -> Result<DrawKind, String> {
        let t0 = Instant::now();
        let slot = self.current_frame;
        self.device
            .wait_for_fences(&[self.in_flight_fences[slot]], true, u64::MAX)
            .map_err(|e| vk_err("wait_for_fences(cracktro)", e))?;
        self.collect_gpu_time(slot);

        if !self.headless && self.swapchain.is_none() {
            return Ok(DrawKind::Skipped);
        }
        let (target_index, image_index_opt) = if self.headless {
            (slot, None)
        } else {
            let swapchain = self.swapchain.ok_or("swapchain absente")?;
            let sem = self.image_available[slot];
            match self.swapchain_loader.acquire_next_image(swapchain, u64::MAX, sem, vk::Fence::null()) {
                Ok((idx, _sub)) => {
                    let idx = idx as usize;
                    if idx >= self.swapchain_image_fences.len() {
                        return Err("index d'image swapchain invalide".to_string());
                    }
                    let prev_fence = self.swapchain_image_fences[idx];
                    if prev_fence != vk::Fence::null() {
                        self.device
                            .wait_for_fences(&[prev_fence], true, u64::MAX)
                            .map_err(|e| vk_err("wait image fence", e))?;
                    }
                    (idx, Some(idx))
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                    let _ = self.recreate_swapchain();
                    return Ok(DrawKind::Skipped);
                }
                Err(e) => return Err(vk_err("acquire_next_image(cracktro)", e)),
            }
        };
        // Même discipline que draw_impl : fence réarmée seulement après acquisition.
        self.device
            .reset_fences(&[self.in_flight_fences[slot]])
            .map_err(|e| vk_err("reset_fences(cracktro)", e))?;

        let ui_count = if let Some(u) = ui {
            let n = u.vertices.len().min(MAX_UI_VERTS);
            if n > 0 {
                std::ptr::copy_nonoverlapping(u.vertices.as_ptr(), self.ui_vptrs[slot], n);
            }
            n
        } else {
            0
        };

        let cmd = self.command_buffers[slot];
        self.device
            .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
            .map_err(|e| vk_err("reset_command_buffer(cracktro)", e))?;
        let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        self.device.begin_command_buffer(cmd, &begin).map_err(|e| vk_err("begin_command_buffer(cracktro)", e))?;
        self.device.cmd_reset_query_pool(cmd, self.query_pool, (slot * 2) as u32, 2);
        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, self.query_pool, (slot * 2) as u32);

        let ow = self.output_extent.width.max(16);
        let oh = self.output_extent.height.max(16);
        let fb_index = image_index_opt.unwrap_or(target_index);
        let rp = self.render_pass.ok_or("render pass absent")?;
        let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] } }];
        let rp_begin = vk::RenderPassBeginInfo::default()
            .render_pass(rp)
            .framebuffer(self.framebuffers[fb_index])
            .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: ow, height: oh } })
            .clear_values(&clear);
        self.device.cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
        self.device.cmd_set_viewport(
            cmd,
            0,
            &[vk::Viewport { x: 0.0, y: 0.0, width: ow as f32, height: oh as f32, min_depth: 0.0, max_depth: 1.0 }],
        );
        self.device.cmd_set_scissor(
            cmd,
            0,
            &[vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: ow, height: oh } }],
        );
        // Fond procédural
        self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.cracktro_pipeline.ok_or("pipeline cracktro absent")?);
        self.device.cmd_push_constants(cmd, self.cracktro_layout, vk::ShaderStageFlags::FRAGMENT, 0, bytemuck::bytes_of(params));
        self.device.cmd_draw(cmd, 3, 1, 0, 0);
        // Overlay typographique / vectoriel
        if ui_count > 0 {
            if let Some(u) = ui {
                self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_pipeline.ok_or("pipeline UI absent")?);
                self.device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_layout, 0, &[self.ui_ds], &[]);
                let upush = UiPush { screen: [ow as f32, oh as f32], ui_scale: u.scale, time: params.time };
                self.device.cmd_push_constants(
                    cmd,
                    self.ui_layout,
                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                    0,
                    bytemuck::bytes_of(&upush),
                );
                self.device.cmd_bind_vertex_buffers(cmd, 0, &[self.ui_vbuffers[slot].buffer], &[0]);
                self.device.cmd_draw(cmd, ui_count as u32, 1, 0, 0);
            }
        }
        self.device.cmd_end_render_pass(cmd);
        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, self.query_pool, (slot * 2 + 1) as u32);
        self.device.end_command_buffer(cmd).map_err(|e| vk_err("end_command_buffer(cracktro)", e))?;

        let cmd = [cmd];
        if self.headless {
            let submit = [vk::SubmitInfo::default().command_buffers(&cmd)];
            self.device
                .queue_submit(self.queue, &submit, self.in_flight_fences[slot])
                .map_err(|e| vk_err("queue_submit(cracktro)", e))?;
        } else {
            let img_i = image_index_opt.unwrap();
            let wait_sem = [self.image_available[slot]];
            let wait_stage = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let signal_sem = [self.render_finished[img_i]];
            let submit = [vk::SubmitInfo::default()
                .wait_semaphores(&wait_sem)
                .wait_dst_stage_mask(&wait_stage)
                .command_buffers(&cmd)
                .signal_semaphores(&signal_sem)];
            self.device
                .queue_submit(self.queue, &submit, self.in_flight_fences[slot])
                .map_err(|e| vk_err("queue_submit(cracktro)", e))?;
            let swapchain = self.swapchain.ok_or("swapchain absente")?;
            let img_idx = img_i as u32;
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&signal_sem)
                .swapchains(std::slice::from_ref(&swapchain))
                .image_indices(std::slice::from_ref(&img_idx));
            match self.swapchain_loader.queue_present(self.queue, &present) {
                Ok(_) | Err(vk::Result::SUBOPTIMAL_KHR) => {}
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.timestamps_pending[slot] = true;
                    self.current_frame = (self.current_frame + 1) % MAX_FRAMES;
                    let _ = self.recreate_swapchain();
                    return Ok(DrawKind::Presented);
                }
                Err(e) => return Err(vk_err("queue_present(cracktro)", e)),
            }
            self.swapchain_image_fences[img_i] = self.in_flight_fences[slot];
        }
        self.timestamps_pending[slot] = true;
        self.current_frame = (self.current_frame + 1) % MAX_FRAMES;
        self.rendered_frames += 1;
        self.cpu_draw_ms_last = t0.elapsed().as_secs_f32() * 1000.0;
        Ok(if self.headless { DrawKind::Headless } else { DrawKind::Presented })
    }

    // ------------------------------------------------------------------------
    // UBO & instances TLAS
    // ------------------------------------------------------------------------
    unsafe fn update_ubo(&mut self, slot: usize, scene: &SceneData) {
        let mut u = SceneUbo::zeroed();
        let cam = &scene.camera;
        let basis = cam.basis();
        let time = scene.time;
        u.cam_pos = [cam.pos.x, cam.pos.y, cam.pos.z, time];
        u.cam_right = [basis.right.x, basis.right.y, basis.right.z, basis.tan_half * basis.aspect];
        u.cam_up = [basis.up.x, basis.up.y, basis.up.z, basis.tan_half];
        u.cam_fwd = [basis.fwd.x, basis.fwd.y, basis.fwd.z, self.rendered_frames as f32];
        u.resolution = [self.render_size.0 as f32, self.render_size.1 as f32, self.output_extent.width as f32, self.output_extent.height as f32];
        u.params = [
            self.settings.point_shadows as f32,
            self.settings.ao_samples as f32,
            if self.settings.reflections { 1.0 } else { 0.0 },
            if self.settings.bloom { 1.0 } else { 0.0 },
        ];

        // Lumière clé froide venant du haut / sud-ouest
        let ld = Vec3::new(-0.40, 0.74, 0.54).normalize();
        u.light_dir = [ld.x, ld.y, ld.z, 4.0];
        u.light_col = [0.72, 0.82, 1.0, 0.0];

        // Lumières ponctuelles dynamiques
        let p = &scene.player;
        let player_vis = if p.visible { 1.0 } else { 0.0 };
        let ppos = Vec3::new(p.wx, 0.95, p.wz);
        u.point_pos[0] = [ppos.x, ppos.y, ppos.z, 5.6];
        u.point_col[0] = [1.0, 0.68, 0.30, 3.8 * player_vis];

        // Lumière 1 : super-gomme restante la plus proche, ou éclat du joueur en mode effrayé
        let mut l1_pos = Vec3::new(0.0, 0.45, 0.0);
        let mut l1_col = [1.0, 0.20, 0.62];
        let mut l1_int = 0.0f32;
        if scene.power_left > 0.0 {
            let pulse = 0.75 + 0.25 * (time * 9.0).sin();
            l1_pos = Vec3::new(p.wx, 1.1, p.wz);
            let blue = [0.25, 0.45, 1.0];
            l1_col = [
                1.0 + (blue[0] - 1.0) * scene.power_left,
                0.20 + (blue[1] - 0.20) * scene.power_left,
                0.62 + (blue[2] - 0.62) * scene.power_left,
            ];
            l1_int = 4.2 * pulse * player_vis;
        } else {
            // La scène ne contient pas la liste complète des gommes ; on place
            // la lumière sur le fruit ou au centre de la maison des fantômes.
            l1_pos = Vec3::new(0.0, 1.4, -3.0);
            l1_col = [1.0, 0.22, 0.66];
            l1_int = 2.4;
        }
        u.point_pos[1] = [l1_pos.x, l1_pos.y, l1_pos.z, 7.8];
        u.point_col[1] = [l1_col[0], l1_col[1], l1_col[2], l1_int];

        // Lumière 2 : halo de Blinky (ou bleu en mode effrayé)
        let g0 = &scene.ghosts[0];
        let mut gcol = g0.color;
        let mut gint = if g0.visible { 3.4 } else { 0.0 };
        if g0.state == 1 || g0.state == 2 {
            gcol = [0.25, 0.42, 1.0];
            gint = 2.8;
        } else if g0.state == 3 {
            gint = 2.0;
        }
        u.point_pos[2] = [g0.wx, g0.y + 0.45, g0.wz, 5.2];
        u.point_col[2] = [gcol[0], gcol[1], gcol[2], gint * if g0.visible { 1.0 } else { 0.0 }];

        // Lumière 3 : lueur magenta de la maison des fantômes
        let hb = 0.8 + 0.2 * (time * 2.1).sin();
        u.point_pos[3] = [0.0, 1.9, -2.2, 9.0];
        u.point_col[3] = [1.0, 0.20, 0.70, 3.6 * hb];

        for i in 0..4 {
            let g = &scene.ghosts[i];
            u.ghost_col[i] = [g.color[0], g.color[1], g.color[2], g.state as f32];
        }
        let fruit_kind = scene.fruit.as_ref().map(|f| f.kind as f32).unwrap_or(0.0);
        let combo = (self.rendered_frames as f32 * 0.0);
        let _ = combo;
        u.game = [scene.power_left, scene.level as f32, fruit_kind, 0.0];
        u.misc = [time, 0.0, 0.0, 0.0];
        std::ptr::write(self.ubo_ptrs[slot], u);
    }

    unsafe fn write_tlas_instances(&mut self, slot: usize, scene: &SceneData) -> Result<(), String> {
        let tlas_capacity = self.tlas[slot].capacity;
        let ptr = self.tlas[slot].instances_ptr;
        let mut n = 0usize;
        let mut push = |blas_index: usize, custom: u32, transform: vk::TransformMatrixKHR| -> Result<(), String> {
            if n >= tlas_capacity {
                return Err("trop d'instances TLAS".to_string());
            }
            let b = &self.blas[blas_index];
            let inst = vk::AccelerationStructureInstanceKHR {
                transform,
                instance_custom_index_and_mask: vk::Packed24_8::new(custom, 0xff),
                instance_shader_binding_table_record_offset_and_flags: vk::Packed24_8::new(0, 0),
                acceleration_structure_reference: vk::AccelerationStructureReferenceKHR {
                    device_handle: b.address,
                },
            };
            std::ptr::write(ptr.add(n), inst);
            n += 1;
            Ok(())
        };
        // 0 : décor statique
        push(BLAS_STATIC, 0, transform_matrix(Mat4::IDENTITY))?;
        // Joueur
        if scene.player.visible {
            let p = scene.player;
            push(
                BLAS_PAC_BASE + p.mouth.min(5),
                1,
                trs_matrix(Vec3::new(p.wx, p.y, p.wz), p.heading, p.scale),
            )?;
        }
        // Fantômes
        for (i, g) in scene.ghosts.iter().enumerate() {
            if g.visible && i < 4 {
                push(
                    BLAS_GHOST,
                    2 + i as u32,
                    trs_matrix(Vec3::new(g.wx, g.y, g.wz), g.heading, 0.43),
                )?;
            }
        }
        // Gommes
        let time = scene.time;
        for pel in &scene.pellets {
            if pel.power {
                let pulse = 1.0 + 0.13 * (time * 6.0 + pel.wx * 0.7).sin();
                push(
                    BLAS_SPHERE,
                    6,
                    trs_matrix(Vec3::new(pel.wx, 0.24, pel.wz), 0.0, 0.19 * pulse),
                )?;
            } else {
                push(BLAS_SPHERE, 7, trs_matrix(Vec3::new(pel.wx, 0.165, pel.wz), 0.0, 0.088))?;
            }
        }
        // Fruit bonus
        if let Some(f) = &scene.fruit {
            let idx = (f.kind.clamp(1, 4) - 1) as usize;
            push(
                BLAS_FRUIT_BASE + idx,
                8,
                trs_matrix(Vec3::new(f.wx, f.y, f.wz), f.spin, f.scale),
            )?;
        }
        self.last_instance_count = n;
        Ok(())
    }

    // ------------------------------------------------------------------------
    // Attente / lecture des résultats
    // ------------------------------------------------------------------------
    pub fn wait_idle(&mut self) -> Result<(), String> {
        unsafe {
            self.device.device_wait_idle().map_err(|e| vk_err("device_wait_idle", e))?;
            for slot in 0..MAX_FRAMES {
                self.collect_gpu_time(slot);
            }
        }
        Ok(())
    }

    /// Copie la dernière image hors écran rendue vers un PNG (RGBA).
    pub fn save_headless_png(&mut self, path: &str) -> Result<(), String> {
        if !self.headless {
            return Err("sauvegarde PNG réservée au mode headless".to_string());
        }
        self.wait_idle()?;
        unsafe {
            if self.rendered_frames == 0 {
                return Err("aucune image rendue".to_string());
            }
            let slot = (self.current_frame + MAX_FRAMES - 1) % MAX_FRAMES;
            let img = &self.headless_finals[slot];
            let (w, h) = (img.width, img.height);
            let size = (w * h * 4) as u64;
            let staging = create_buffer(
                &self.instance,
                &self.device,
                self.physical_device,
                size,
                vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                false,
            )?;
            let cmd = self.begin_temp_command()?;
            image_barrier(
                &self.device,
                cmd,
                img.image,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::AccessFlags::empty(),
                vk::AccessFlags::TRANSFER_READ,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            );
            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .mip_level(0)
                        .base_array_layer(0)
                        .layer_count(1),
                )
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D { width: w, height: h, depth: 1 });
            self.device.cmd_copy_image_to_buffer(
                cmd,
                img.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                staging.buffer,
                &[region],
            );
            image_barrier(
                &self.device,
                cmd,
                img.image,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::AccessFlags::TRANSFER_READ,
                vk::AccessFlags::empty(),
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            );
            self.end_temp_command(cmd)?;
            let p = self.device.map_memory(staging.memory, 0, size, vk::MemoryMapFlags::empty()).map_err(|e| vk_err("map(readback)", e))? as *const u8;
            let bytes = std::slice::from_raw_parts(p, size as usize);
            let mut rgba = vec![0u8; (w * h * 4) as usize];
            // Format B8G8R8A8_UNORM -> RGBA
            for px in (0..(w * h) as usize) {
                rgba[px * 4] = bytes[px * 4 + 2];
                rgba[px * 4 + 1] = bytes[px * 4 + 1];
                rgba[px * 4 + 2] = bytes[px * 4];
                rgba[px * 4 + 3] = 255;
            }
            self.device.unmap_memory(staging.memory);
            staging.destroy(&self.device);
            let file = std::fs::File::create(path).map_err(|e| format!("création {path} : {e}"))?;
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().map_err(|e| format!("png header : {e}"))?;
            writer.write_image_data(&rgba).map_err(|e| format!("png data : {e}"))?;
        }
        Ok(())
    }

    /// Nettoie proprement (appelé à la sortie de l'application).
    pub fn shutdown(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.destroy_render_pass_and_pipelines();
            self.destroy_render_targets();
            if self.bloom_pipeline != vk::Pipeline::null() {
                self.device.destroy_pipeline(self.bloom_pipeline, None);
            }
            if self.post_pipeline != vk::Pipeline::null() {
                self.device.destroy_pipeline(self.post_pipeline, None);
            }
            if self.rt_pipeline != vk::Pipeline::null() {
                self.device.destroy_pipeline(self.rt_pipeline, None);
            }
            if !self.pipeline_cache.is_null() {
                self.device.destroy_pipeline_cache(self.pipeline_cache, None);
            }
            for t in self.tlas.drain(..) {
                self.accel_loader.destroy_acceleration_structure(t.handle, None);
                t.buffer.destroy(&self.device);
                t.scratch.destroy(&self.device);
                t.instances.destroy(&self.device);
            }
            for b in self.blas.drain(..) {
                self.accel_loader.destroy_acceleration_structure(b.handle, None);
                b.buffer.destroy(&self.device);
            }
            if self.sbt_buffer.buffer != vk::Buffer::null() {
                self.sbt_buffer.destroy(&self.device);
            }
            for b in self.ubo_buffers.drain(..) {
                b.destroy(&self.device);
            }
            for b in self.ui_vbuffers.drain(..) {
                b.destroy(&self.device);
            }
            if self.font_staging.buffer != vk::Buffer::null() {
                self.font_staging.destroy(&self.device);
            }
            if self.font_image.image != vk::Image::null() {
                self.font_image.destroy(&self.device);
            }
            if self.desc_pool != vk::DescriptorPool::null() {
                self.device.destroy_descriptor_pool(self.desc_pool, None);
            }
            for l in [
                self.rt_layout,
                self.bloom_layout,
                self.post_layout,
                self.fxaa_layout,
                self.ui_layout,
                self.cracktro_layout,
            ] {
                if l != vk::PipelineLayout::null() {
                    self.device.destroy_pipeline_layout(l, None);
                }
            }
            for l in [self.rt_dsl, self.bloom_dsl, self.post_dsl, self.fxaa_dsl, self.ui_dsl] {
                if l != vk::DescriptorSetLayout::null() {
                    self.device.destroy_descriptor_set_layout(l, None);
                }
            }
            if self.query_pool != vk::QueryPool::null() {
                self.device.destroy_query_pool(self.query_pool, None);
            }
            for i in 0..MAX_FRAMES {
                self.device.destroy_semaphore(self.image_available[i], None);
                self.device.destroy_fence(self.in_flight_fences[i], None);
            }
            for sem in self.render_finished.drain(..) {
                self.device.destroy_semaphore(sem, None);
            }
            self.device.destroy_sampler(self.sampler_linear, None);
            self.device.destroy_command_pool(self.command_pool, None);
            self.destroy_swapchain_objects();
            if let Some(s) = self.surface.take() {
                self.surface_loader.destroy_surface(s, None);
            }
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }

    pub fn swapchain_image_count(&self) -> usize {
        self.swapchain_images.len()
    }
}

// Champs additionnels (hors implémentation principale pour la lisibilité)
impl Renderer {
    pub fn set_scale_override(&mut self, scale: Option<f32>) {
        self.scale_override = scale;
        unsafe {
            let _ = self.device.device_wait_idle();
            if let Err(e) = self.create_render_targets_and_descriptors() {
                eprintln!("[renderer] set_scale_override : {e}");
            }
        }
    }
}

// ----------------------------------------------------------------------------
// Fonctions libres
// ----------------------------------------------------------------------------
fn raw_ext_names_contains(exts: &[vk::ExtensionProperties], name: &CStr) -> bool {
    exts.iter().any(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) } == name)
}

fn scene_instance_count(scene: &SceneData) -> usize {
    1 + usize::from(scene.player.visible)
        + scene.ghosts.iter().filter(|g| g.visible).count()
        + scene.pellets.len()
        + usize::from(scene.fruit.is_some())
}
