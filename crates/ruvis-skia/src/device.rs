//! Own the loader, Vulkan instance and graphics queue for one event thread.
use ash::{khr, vk, vk::Handle};
use skia_safe::gpu;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    ffi::CStr,
    sync::{Arc, Mutex, Weak},
};

struct Owner;
static EVENT_THREAD: Mutex<Weak<Owner>> = Mutex::new(Weak::new());
thread_local! {
    static OWNER: RefCell<Weak<Owner>> = const { RefCell::new(Weak::new()) };
    static DEVICES: RefCell<BTreeMap<Option<u64>,Weak<Vulkan>>> = const { RefCell::new(BTreeMap::new()) };
}

fn reserve() -> Result<Arc<Owner>, String> {
    OWNER.with(|current| {
        if let Some(owner) = current.borrow().upgrade() {
            return Ok(owner);
        }
        let mut active = EVENT_THREAD.lock().unwrap_or_else(|e| e.into_inner());
        if active.upgrade().is_some() {
            return Err("Vulkan device reserved on another event thread".into());
        }
        let owner = Arc::new(Owner);
        *active = Arc::downgrade(&owner);
        *current.borrow_mut() = active.clone();
        Ok(owner)
    })
}

pub(super) struct Vulkan {
    pub entry: ash::Entry,
    pub instance: ash::Instance,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    pub family: u32,
    pub queue: vk::Queue,
    pub renderer: String,
    pub timestamp: Option<(u32, f32)>,
    extensions: Vec<&'static CStr>,
    device_extensions: Vec<&'static CStr>,
    owner: Arc<Owner>,
}

#[cfg(windows)]
pub struct PreparedDisplay(Option<u64>, Arc<Vulkan>);
#[cfg(windows)]
pub struct DisplayLease {
    pub(super) _vk: Arc<Vulkan>,
    pub(super) _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
#[cfg(windows)]
impl PreparedDisplay {
    pub fn attach(self) -> DisplayLease {
        self.1.cache(self.0);
        DisplayLease {
            _vk: self.1,
            _thread: Default::default(),
        }
    }
    pub(super) fn create(adapter: Option<u64>) -> Result<Self, String> {
        Ok(Self(adapter, Arc::new(Vulkan::create(adapter)?)))
    }
}

fn platform_extensions() -> &'static [&'static CStr] {
    #[cfg(windows)]
    {
        &[khr::win32_surface::NAME]
    }
    #[cfg(target_os = "linux")]
    {
        &[
            khr::xlib_surface::NAME,
            khr::xcb_surface::NAME,
            khr::wayland_surface::NAME,
        ]
    }
    #[cfg(target_os = "macos")]
    {
        &[
            ash::ext::metal_surface::NAME,
            khr::portability_enumeration::NAME,
        ]
    }
}

impl Vulkan {
    pub(super) fn open(adapter: Option<u64>) -> Result<(Arc<Self>, bool), String> {
        if std::env::var_os("RUVIS_DISABLE_VULKAN").is_some() {
            return Err("Cannot load Vulkan: disabled by host".into());
        }
        if let Some(vk) = DEVICES.with(|cache| cache.borrow().get(&adapter).and_then(Weak::upgrade))
        {
            return Ok((vk, true));
        }
        let device = Arc::new(Self::create(adapter)?);
        device.cache(adapter);
        Ok((device, false))
    }

    fn cache(self: &Arc<Self>, adapter: Option<u64>) {
        OWNER.with(|current| *current.borrow_mut() = Arc::downgrade(&self.owner));
        DEVICES.with(|cache| {
            let mut entries = cache.borrow_mut();
            entries.retain(|_, weak| weak.strong_count() != 0);
            entries.insert(adapter, Arc::downgrade(self));
        })
    }

    fn create(adapter: Option<u64>) -> Result<Self, String> {
        if std::env::var_os("RUVIS_DISABLE_VULKAN").is_some() {
            return Err("Cannot load Vulkan: disabled by host".into());
        }
        let owner = reserve()?;
        #[cfg(not(windows))]
        if adapter.is_some() {
            return Err("DXGI adapter selection requires Windows".into());
        }
        // SAFETY: load the platform Vulkan loader. Keep Entry alive past all devices.
        let entry = unsafe {
            #[cfg(windows)]
            {
                let root = std::env::var_os("SystemRoot").ok_or("SystemRoot unavailable")?;
                ash::Entry::load_from(
                    std::path::PathBuf::from(root)
                        .join("System32")
                        .join("vulkan-1.dll"),
                )
            }
            #[cfg(not(windows))]
            {
                ash::Entry::load()
            }
        }
        .map_err(|e| format!("Cannot load Vulkan: {e}"))?;
        let info = vk::ApplicationInfo::default()
            .application_name(c"Ruvis")
            .api_version(vk::API_VERSION_1_1);
        // SAFETY: no layer filter. Extension names below are static NUL-terminated strings.
        let supported = unsafe { entry.enumerate_instance_extension_properties(None) }
            .map_err(|e| e.to_string())?;
        let mut extensions = Vec::new();
        if supported
            .iter()
            .any(|p| p.extension_name_as_c_str() == Ok(khr::surface::NAME))
        {
            extensions.push(khr::surface::NAME);
            for &name in platform_extensions() {
                if supported
                    .iter()
                    .any(|p| p.extension_name_as_c_str() == Ok(name))
                {
                    extensions.push(name);
                }
            }
        }
        let names: Vec<_> = extensions.iter().map(|e| e.as_ptr()).collect();
        let config = vk::InstanceCreateInfo::default()
            .application_info(&info)
            .enabled_extension_names(&names);
        #[cfg(target_os = "macos")]
        let config = if extensions.contains(&khr::portability_enumeration::NAME) {
            config.flags(vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR)
        } else {
            config
        };
        // SAFETY: config borrows the extension list and app info for this call.
        let instance = unsafe { entry.create_instance(&config, None) }
            .map_err(|e| format!("Vulkan 1.1: {e}"))?;
        let candidate = match select(&instance, adapter, extensions.contains(&khr::surface::NAME)) {
            Ok(v) => v,
            Err(error) => {
                // SAFETY: no logical device was created.
                unsafe { instance.destroy_instance(None) };
                return Err(error);
            }
        };
        let Candidate {
            physical,
            device,
            family,
            renderer,
            timestamp,
            device_extensions,
        } = candidate;
        // SAFETY: the selected family was enabled with one queue.
        let queue = unsafe { device.get_device_queue(family, 0) };
        Ok(Self {
            entry,
            instance,
            physical,
            device,
            queue,
            family,
            renderer,
            timestamp,
            extensions,
            device_extensions,
            owner,
        })
    }

    pub(super) fn supports_window(
        &self,
        display: winit::raw_window_handle::RawDisplayHandle,
    ) -> bool {
        self.device_extensions.contains(&khr::swapchain::NAME)
            && ash_window::enumerate_required_extensions(display).is_ok_and(|required| {
                required.iter().all(|&p| {
                    // SAFETY: ash-window returns static Vulkan extension names.
                    self.extensions.contains(&unsafe { CStr::from_ptr(p) })
                })
            })
    }

    pub(super) fn context(&self) -> Result<gpu::DirectContext, String> {
        use gpu::vk as sk;
        // SAFETY: Ganesh receives only enabled extensions and device handles.
        // The Driver keeps this instance and the loader alive until the context drops.
        unsafe {
            let resolve = |request| {
                match request {
                    sk::GetProcOf::Instance(i, n) => self
                        .entry
                        .get_instance_proc_addr(vk::Instance::from_raw(i as _), n),
                    sk::GetProcOf::Device(d, n) => self
                        .instance
                        .get_device_proc_addr(vk::Device::from_raw(d as _), n),
                }
                .map(|f| f as _)
                .unwrap_or(std::ptr::null())
            };
            let names = |v: &[&'static CStr]| {
                v.iter()
                    .map(|n| n.to_str().expect("ASCII extension"))
                    .collect::<Vec<_>>()
            };
            let backend = sk::BackendContext::new_builder(
                self.instance.handle().as_raw() as _,
                self.physical.as_raw() as _,
                self.device.handle().as_raw() as _,
                (self.queue.as_raw() as _, self.family as usize),
                &resolve,
                Some(vk::API_VERSION_1_1.into()),
            )
            .with_extensions(&names(&self.extensions), &names(&self.device_extensions))
            .build();
            gpu::direct_contexts::make_vulkan(&backend, None)
                .ok_or_else(|| "Skia Vulkan context unavailable".into())
        }
    }
}

struct Candidate {
    physical: vk::PhysicalDevice,
    device: ash::Device,
    family: u32,
    renderer: String,
    timestamp: Option<(u32, f32)>,
    device_extensions: Vec<&'static CStr>,
}

fn select(instance: &ash::Instance, adapter: Option<u64>, wsi: bool) -> Result<Candidate, String> {
    let allow_cpu = std::env::var_os("RUVIS_ALLOW_SOFTWARE_VULKAN").as_deref()
        == Some(std::ffi::OsStr::new("1"));
    // SAFETY: device enumeration and all property queries use this live instance.
    let mut list = unsafe { instance.enumerate_physical_devices() }.map_err(|e| e.to_string())?;
    list.sort_by_key(|&p| {
        match unsafe { instance.get_physical_device_properties(p) }.device_type {
            vk::PhysicalDeviceType::DISCRETE_GPU => 0,
            vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
            vk::PhysicalDeviceType::CPU => 3,
            _ => 2,
        }
    });
    let mut reason = "No matching Vulkan 1.1 graphics device".to_string();
    for physical in list {
        // SAFETY: the chained ID output lives through the query and its fields are copied.
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        unsafe { instance.get_physical_device_properties2(physical, &mut props) };
        let p = props.properties;
        let cpu = p.device_type == vk::PhysicalDeviceType::CPU;
        let luid = (id.device_luid_valid != 0).then(|| u64::from_le_bytes(id.device_luid));
        if p.api_version < vk::API_VERSION_1_1
            || (cpu && !allow_cpu)
            || (adapter.is_some() && adapter != luid)
        {
            continue;
        }
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let Some((i, q)) = families
            .iter()
            .enumerate()
            .find(|(_, q)| q.queue_count != 0 && q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        else {
            continue;
        };
        let family = i as u32;
        let properties = unsafe { instance.enumerate_device_extension_properties(physical) }
            .map_err(|e| e.to_string())?;
        let has = |name| {
            properties
                .iter()
                .any(|p| p.extension_name_as_c_str() == Ok(name))
        };
        let mut device_extensions = Vec::new();
        if wsi && has(khr::swapchain::NAME) {
            device_extensions.push(khr::swapchain::NAME);
        }
        #[cfg(target_os = "macos")]
        if has(khr::portability_subset::NAME) {
            device_extensions.push(khr::portability_subset::NAME);
        }
        let names: Vec<_> = device_extensions.iter().map(|e| e.as_ptr()).collect();
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let config = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&names);
        // SAFETY: extension and queue slices are valid and supported by this device.
        let device = match unsafe { instance.create_device(physical, &config, None) } {
            Ok(d) => d,
            Err(e) => {
                reason = format!("Vulkan device creation: {e}");
                continue;
            }
        };
        let name = p
            .device_name_as_c_str()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        let renderer = format!(
            "Skia Vulkan ({name}{})",
            if cpu { ", software" } else { "" }
        );
        let timestamp = (q.timestamp_valid_bits > 0)
            .then_some((q.timestamp_valid_bits, p.limits.timestamp_period));
        return Ok(Candidate {
            physical,
            device,
            family,
            renderer,
            timestamp,
            device_extensions,
        });
    }
    Err(reason)
}

impl Drop for Vulkan {
    fn drop(&mut self) {
        // SAFETY: final owner. No presenters or Skia contexts remain.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}
