//! Shows our picture on the in-game phone's own 3D screen.
//!
//! The phone's screen is a 512x1024 R8G8B8A8_UNORM_SRGB render target (measured on 1.0.2.1),
//! made again at every opening. We watch the views the game makes of it (the ID3D12Device's
//! own functions) and, while the app is open, point them at a texture of ours. The game's
//! texture, files and code are not changed. Same method as our former VISE patch
//! (validated in game on 15-16/12/2026), without VISE.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;
use windows::core::{IUnknown_Vtbl, Interface};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use super::raster::{H, W};

// ID3D12Device's table (d3d12.h)
const SLOT_CBV: usize = 17;
const SLOT_SRV: usize = 18;
const SLOT_UAV: usize = 19;
const SLOT_COPY: usize = 23;
const SLOT_COPY_SIMPLE: usize = 24;

const MAX_SCREENS: usize = 16;
const MAX_VIEWS: usize = 4096;
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;

type CbvFn = unsafe extern "system" fn(*mut c_void, *const c_void, usize);
type SrvFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *const D3D12_SHADER_RESOURCE_VIEW_DESC, usize);
type UavFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *const c_void, usize);
type CopyFn = unsafe extern "system" fn(*mut c_void, u32, *const usize, *const u32, u32, *const usize, *const u32, i32);
type CopySimpleFn = unsafe extern "system" fn(*mut c_void, u32, usize, usize, i32);

static ORIGINAL: [AtomicPtr<c_void>; 5] = [const { AtomicPtr::new(std::ptr::null_mut()) }; 5];
static STEP: AtomicUsize = AtomicUsize::new(0);
/// Views known, and the span of addresses they sit in: most calls are elsewhere and cost nothing.
static VIEWS: AtomicUsize = AtomicUsize::new(0);
static LOW: AtomicUsize = AtomicUsize::new(usize::MAX);
static HIGH: AtomicUsize = AtomicUsize::new(0);
/// The game's screen whose views show `OURS` (null: nothing replaced).
static SCREEN: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static OURS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

#[derive(Clone, Copy)]
struct View {
    screen: usize,
    desc: Option<D3D12_SHADER_RESOURCE_VIEW_DESC>,
    copied: bool, // made by CopyDescriptorsSimple, not by CreateShaderResourceView
}

struct Screen {
    texture: ID3D12Resource, // one reference held, so its address is not reused
    last: Instant,
}

struct Known {
    screens: Vec<Screen>,
    views: BTreeMap<usize, View>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known { screens: Vec::new(), views: BTreeMap::new() });

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Only our reference is left: the game let go of the texture.
unsafe fn only_ours(t: &ID3D12Resource) -> bool {
    let raw = t.as_raw();
    let vt = *raw.cast::<*const IUnknown_Vtbl>();
    ((*vt).AddRef)(raw);
    ((*vt).Release)(raw) == 1
}

impl Known {
    fn count(&self) {
        VIEWS.store(self.views.len(), Release);
    }

    fn forget(&mut self, start: usize, end: usize) {
        let gone: Vec<usize> = self.views.range(start..end).map(|(k, _)| *k).collect();
        for k in gone {
            self.views.remove(&k);
        }
        self.count();
    }

    fn remember(&mut self, at: usize, v: View) {
        if self.views.len() >= MAX_VIEWS && !self.views.contains_key(&at) {
            self.views.pop_first();
        }
        self.views.insert(at, v);
        LOW.fetch_min(at, AcqRel);
        HIGH.fetch_max(at, AcqRel);
        self.count();
    }

    /// Notes a phone screen (new or seen again). The ones the game let go of are dropped; when
    /// full, the least recently used makes room. Never the one being shown.
    unsafe fn screen(&mut self, t: &ID3D12Resource) {
        let raw = t.as_raw();
        if let Some(s) = self.screens.iter_mut().find(|s| s.texture.as_raw() == raw) {
            s.last = Instant::now();
            return;
        }
        let shown = SCREEN.load(Acquire);
        let mut gone: Vec<usize> = self.screens.iter()
            .filter(|s| s.texture.as_raw() != shown && only_ours(&s.texture))
            .map(|s| s.texture.as_raw() as usize).collect();
        if gone.is_empty() && self.screens.len() >= MAX_SCREENS {
            gone.extend(self.screens.iter().filter(|s| s.texture.as_raw() != shown)
                .min_by_key(|s| s.last).map(|s| s.texture.as_raw() as usize));
        }
        self.views.retain(|_, v| !gone.contains(&v.screen));
        self.screens.retain(|s| !gone.contains(&(s.texture.as_raw() as usize)));
        self.count();
        self.screens.push(Screen { texture: t.clone(), last: Instant::now() });
    }
}

/// Could [start, end) hold a view of a phone screen?
fn near(start: usize, end: usize) -> bool {
    VIEWS.load(Acquire) != 0 && end > LOW.load(Acquire) && start <= HIGH.load(Acquire)
}

fn is_phone_screen(d: &D3D12_RESOURCE_DESC) -> bool {
    d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D && d.Width == W as u64 && d.Height == H && d.Format == FORMAT
        && d.Flags == D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET && d.DepthOrArraySize == 1 && d.MipLevels == 1
        && d.SampleDesc.Count == 1
}

fn our_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: FORMAT,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
    }
}

unsafe fn original_srv(dev: *mut c_void, t: *mut c_void, desc: *const D3D12_SHADER_RESOURCE_VIEW_DESC, at: usize) {
    let f: SrvFn = std::mem::transmute(ORIGINAL[1].load(Acquire));
    f(dev, t, desc, at)
}

/// What a view of `screen` must show now: our texture, or null for the game's.
fn replacement(screen: usize) -> *mut c_void {
    let s = SCREEN.load(Acquire);
    if !s.is_null() && s as usize == screen { OURS.load(Acquire) } else { std::ptr::null_mut() }
}

unsafe extern "system" fn hook_cbv(dev: *mut c_void, desc: *const c_void, at: usize) {
    let f: CbvFn = std::mem::transmute(ORIGINAL[0].load(Acquire));
    f(dev, desc, at);
    if near(at, at + 1) {
        known().forget(at, at + 1);
    }
}

unsafe extern "system" fn hook_uav(dev: *mut c_void, t: *mut c_void, counter: *mut c_void, desc: *const c_void, at: usize) {
    let f: UavFn = std::mem::transmute(ORIGINAL[2].load(Acquire));
    f(dev, t, counter, desc, at);
    if near(at, at + 1) {
        known().forget(at, at + 1);
    }
}

unsafe extern "system" fn hook_srv(dev: *mut c_void, t: *mut c_void, desc: *const D3D12_SHADER_RESOURCE_VIEW_DESC, at: usize) {
    if !t.is_null() && t != OURS.load(Acquire) {
        let res = ManuallyDrop::new(ID3D12Resource::from_raw(t)); // borrowed from the game
        if is_phone_screen(&res.GetDesc()) {
            {
                let mut k = known();
                k.screen(&res);
                k.remember(at, View { screen: t as usize, desc: desc.as_ref().copied(), copied: false });
            }
            let ours = replacement(t as usize);
            if ours.is_null() {
                original_srv(dev, t, desc, at);
            } else {
                original_srv(dev, ours, &our_view(), at);
            }
            return;
        }
    }
    if near(at, at + 1) {
        known().forget(at, at + 1);
    }
    original_srv(dev, t, desc, at)
}

unsafe extern "system" fn hook_copy_simple(dev: *mut c_void, n: u32, dst: usize, src: usize, kind: i32) {
    let f: CopySimpleFn = std::mem::transmute(ORIGINAL[4].load(Acquire));
    f(dev, n, dst, src, kind);
    let span = n as usize * STEP.load(Relaxed);
    if kind != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV.0 || span == 0 || !(near(src, src + span) || near(dst, dst + span)) {
        return;
    }
    let mut again = Vec::new();
    {
        let mut k = known();
        let found: Vec<(usize, View)> = k.views.range(src..src + span)
            .map(|(at, v)| (dst + (at - src), View { copied: true, ..*v })).collect();
        k.forget(dst, dst + span);
        let now = Instant::now();
        for (at, v) in found {
            k.remember(at, v);
            if let Some(s) = k.screens.iter_mut().find(|s| s.texture.as_raw() as usize == v.screen) {
                s.last = now;
            }
            let ours = replacement(v.screen);
            if !ours.is_null() {
                again.push((at, ours));
            }
        }
    }
    for (at, ours) in again {
        original_srv(dev, ours, &our_view(), at);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn hook_copy(dev: *mut c_void, dn: u32, dst: *const usize, ds: *const u32, sn: u32, src: *const usize, ss: *const u32, kind: i32) {
    let f: CopyFn = std::mem::transmute(ORIGINAL[3].load(Acquire));
    f(dev, dn, dst, ds, sn, src, ss, kind);
    if kind != D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV.0 || dst.is_null() || VIEWS.load(Acquire) == 0 {
        return;
    }
    for i in 0..dn as usize {
        let n = if ds.is_null() { 1 } else { *ds.add(i) as usize };
        let (a, b) = (*dst.add(i), *dst.add(i) + n * STEP.load(Relaxed));
        if near(a, b) {
            known().forget(a, b);
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
}

unsafe fn swap_slot(slot: *mut *mut c_void, value: *mut c_void, keep: &AtomicPtr<c_void>) -> bool {
    let mut old = 0;
    if VirtualProtect(slot.cast(), 8, 4, &mut old) == 0 { // PAGE_READWRITE
        return false;
    }
    keep.store(*slot, SeqCst); // before the swap: the game may call in right away
    (*slot.cast::<AtomicPtr<c_void>>()).store(value, SeqCst);
    let mut ignored = 0;
    VirtualProtect(slot.cast(), 8, old, &mut ignored);
    true
}

unsafe fn install_once() -> Result<(), String> {
    let mut dev: Option<ID3D12Device> = None;
    D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev).map_err(|e| format!("D3D12CreateDevice: {e}"))?;
    let dev = dev.ok_or("no Direct3D 12 device")?;
    STEP.store(dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize, Release);
    super::pin_module();
    let table = *dev.as_raw().cast::<*mut *mut c_void>();
    for (i, slot, f) in [
        (4, SLOT_COPY_SIMPLE, hook_copy_simple as *mut c_void),
        (3, SLOT_COPY, hook_copy as *mut c_void),
        (0, SLOT_CBV, hook_cbv as *mut c_void),
        (2, SLOT_UAV, hook_uav as *mut c_void),
        (1, SLOT_SRV, hook_srv as *mut c_void), // last: only this one starts the tracking
    ] {
        if !swap_slot(table.add(slot), f, &ORIGINAL[i]) {
            return Err(format!("device function {slot} is not writable"));
        }
    }
    std::mem::forget(dev); // keeps Direct3D loaded as long as we are in its table
    Ok(())
}

/// Watches the device functions. Every ID3D12Device of the process shares the same table, so a
/// device of ours is enough to reach it. Once per process; call it when the game draws already.
pub fn install() -> Result<(), String> {
    static DONE: Mutex<Option<Result<(), String>>> = Mutex::new(None);
    DONE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| unsafe { install_once() }).clone()
}

/// Makes every known view of `screen` again, from our texture or from the game's own.
unsafe fn rewrite(screen: usize, ours: Option<&ID3D12Resource>) -> usize {
    let (texture, views) = {
        let k = known();
        let Some(s) = k.screens.iter().find(|s| s.texture.as_raw() as usize == screen) else { return 0 };
        let v: Vec<(usize, View)> = k.views.iter().filter(|(_, v)| v.screen == screen).map(|(a, v)| (*a, *v)).collect();
        (s.texture.clone(), v)
    };
    let mut dev: Option<ID3D12Device> = None;
    let _ = texture.GetDevice(&mut dev);
    let Some(dev) = dev else { return 0 };
    // the views made from the texture first, then their copies
    for (at, v) in views.iter().filter(|(_, v)| !v.copied).chain(views.iter().filter(|(_, v)| v.copied)) {
        match ours {
            Some(o) => original_srv(dev.as_raw(), o.as_raw(), &our_view(), *at),
            None => original_srv(dev.as_raw(), texture.as_raw(), v.desc.as_ref().map_or(std::ptr::null(), |d| d), *at),
        }
    }
    views.len()
}

/// Our texture and what fills it, on the game's own device. The copy has its own queue: the
/// game's is never touched. The texture allows simultaneous access: one queue writes it while
/// another reads, without barriers in the game's lists.
struct Gpu {
    device: usize,
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    event: HANDLE,
    value: u64,
    upload: ID3D12Resource,
    mapped: *mut u8,
    texture: ID3D12Resource,
}

const ROW: usize = W as usize * 4; // 2048: already a multiple of D3D12's 256-byte pitch

impl Gpu {
    unsafe fn new(dev: &ID3D12Device) -> windows::core::Result<Gpu> {
        let kind = D3D12_COMMAND_LIST_TYPE_COPY;
        let queue: ID3D12CommandQueue = dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() })?;
        let allocator: ID3D12CommandAllocator = dev.CreateCommandAllocator(kind)?;
        let list: ID3D12GraphicsCommandList = dev.CreateCommandList(0, kind, &allocator, None)?;
        list.Close()?;
        let fence: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        let heap = |t| D3D12_HEAP_PROPERTIES { Type: t, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
        let sample = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
        let mut upload: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&heap(D3D12_HEAP_TYPE_UPLOAD), D3D12_HEAP_FLAG_NONE, &D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: (ROW * H as usize) as u64, Height: 1, DepthOrArraySize: 1,
            MipLevels: 1, SampleDesc: sample, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
        }, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut upload)?;
        let upload = upload.ok_or_else(windows::core::Error::empty)?;
        let mut mapped = std::ptr::null_mut();
        upload.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut mapped))?;
        let mut texture: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&heap(D3D12_HEAP_TYPE_DEFAULT), D3D12_HEAP_FLAG_NONE, &D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: W as u64, Height: H, DepthOrArraySize: 1, MipLevels: 1,
            Format: FORMAT, SampleDesc: sample, Flags: D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, ..Default::default()
        }, D3D12_RESOURCE_STATE_COMMON, None, &mut texture)?;
        Ok(Gpu {
            device: dev.as_raw() as usize, queue, allocator, list, fence, event: CreateEventW(None, false, false, None)?,
            value: 0, upload, mapped: mapped.cast(), texture: texture.ok_or_else(windows::core::Error::empty)?,
        })
    }

    /// Copies a 512x1024 RGBA picture into the texture and waits for the graphics card.
    unsafe fn fill(&mut self, rgba: &[u8]) -> Result<(), String> {
        if rgba.len() != ROW * H as usize {
            return Err("picture size".into());
        }
        if self.fence.GetCompletedValue() < self.value {
            return Err("the last copy is still running".into());
        }
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), self.mapped, rgba.len());
        let err = |e: windows::core::Error| format!("copy: {e}");
        self.allocator.Reset().map_err(err)?;
        self.list.Reset(&self.allocator, None).map_err(err)?;
        let mut to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(self.texture.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let mut from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(self.upload.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: FORMAT, Width: W, Height: H, Depth: 1, RowPitch: ROW as u32 },
            } },
        };
        self.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        ManuallyDrop::drop(&mut to.pResource);
        ManuallyDrop::drop(&mut from.pResource);
        self.list.Close().map_err(err)?;
        self.queue.ExecuteCommandLists(&[Some(self.list.cast().map_err(err)?)]);
        self.value += 1;
        self.queue.Signal(&self.fence, self.value).map_err(err)?;
        self.fence.SetEventOnCompletion(self.value, self.event).map_err(err)?;
        if WaitForSingleObject(self.event, 500) != WAIT_OBJECT_0 {
            return Err("the copy took too long".into());
        }
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

/// Used from one thread (the phone's); the hooks only read the atomics above.
#[derive(Default)]
pub struct Handset {
    gpu: Option<Gpu>,
    shown: usize,
}

impl Handset {
    /// The phone's screen in use: it has views, and it is the last one the game used.
    fn current() -> Option<ID3D12Resource> {
        let k = known();
        let used = |raw: usize| k.views.values().any(|v| v.screen == raw);
        k.screens.iter().filter(|s| used(s.texture.as_raw() as usize)).max_by_key(|s| s.last).map(|s| s.texture.clone())
    }

    /// Puts the picture on the phone. `rgba` None: the last one, on the screen in use now (the
    /// game makes a new one when the phone is opened again). False: no phone screen yet.
    pub fn show(&mut self, rgba: Option<&[u8]>) -> Result<bool, String> {
        let Some(screen) = Self::current() else {
            self.hide();
            return Ok(false);
        };
        let raw = screen.as_raw();
        unsafe {
            let mut dev: Option<ID3D12Device> = None;
            screen.GetDevice(&mut dev).map_err(|e| e.to_string())?;
            let dev = dev.ok_or("no device")?;
            if self.gpu.as_ref().is_none_or(|g| g.device != dev.as_raw() as usize) {
                self.hide();
                let gpu = Gpu::new(&dev).map_err(|e| format!("texture: {e}"))?;
                if let Some(old) = self.gpu.replace(gpu) {
                    std::mem::forget(old); // a view may still point at its texture
                }
            }
            let Some(gpu) = self.gpu.as_mut() else { return Ok(false) };
            if let Some(px) = rgba {
                gpu.fill(px)?;
            }
            if gpu.value == 0 {
                return Ok(false); // nothing drawn yet
            }
            let texture = gpu.texture.clone();
            if self.shown != raw as usize {
                self.hide();
                OURS.store(texture.as_raw(), Release);
                SCREEN.store(raw, Release);
                self.shown = raw as usize;
                if rewrite(self.shown, Some(&texture)) == 0 {
                    self.hide();
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// The game's own screen again.
    pub fn hide(&mut self) {
        if self.shown != 0 {
            SCREEN.store(std::ptr::null_mut(), Release);
            unsafe { rewrite(self.shown, None) };
            self.shown = 0;
        }
    }
}

#[cfg(test)]
#[path = "handset_test.rs"]
mod tests;
