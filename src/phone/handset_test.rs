//! A stand-in for the game on this PC's real graphics card: a phone screen made like the game's,
//! a view of it, a copy of that view where shaders read, and a shader that samples it.

use super::*;
use windows::core::s;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;

const ONE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };

struct Game {
    dev: ID3D12Device,
    cpu: ID3D12DescriptorHeap,
    gpu: ID3D12DescriptorHeap,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    out: ID3D12Resource,
    back: ID3D12Resource,
}

fn heap_props(t: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES { Type: t, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() }
}

unsafe fn buffer(dev: &ID3D12Device, heap: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let mut r = None;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 256, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
        SampleDesc: ONE, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: flags, ..Default::default()
    };
    dev.CreateCommittedResource(&heap_props(heap), D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r).unwrap();
    r.unwrap()
}

unsafe fn barrier(l: &ID3D12GraphicsCommandList, r: &ID3D12Resource, a: D3D12_RESOURCE_STATES, b: D3D12_RESOURCE_STATES) {
    let mut x = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: ManuallyDrop::new(Some(r.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: a,
                StateAfter: b,
            }),
        },
    };
    l.ResourceBarrier(std::slice::from_ref(&x));
    ManuallyDrop::drop(&mut (*x.Anonymous.Transition).pResource);
}

impl Game {
    unsafe fn new() -> Game {
        let mut dev: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut dev).expect("a Direct3D 12 device");
        let dev = dev.unwrap();
        let heap = |flags| -> ID3D12DescriptorHeap {
            dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 16, Flags: flags, NodeMask: 0,
            }).unwrap()
        };
        let code = b"Texture2D<float4> t : register(t0); RWByteAddressBuffer o : register(u0);
            [numthreads(1,1,1)] void main() { o.Store4(0, (uint4)(t.Load(int3(100, 200, 0)) * 255.0 + 0.5)); }";
        let mut cs: Option<ID3DBlob> = None;
        D3DCompile(code.as_ptr().cast(), code.len(), None, None, None, s!("main"), s!("cs_5_0"), 0, 0, &mut cs, None).expect("shader");
        let cs = cs.unwrap();
        let ranges = [D3D12_DESCRIPTOR_RANGE { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: 1, ..Default::default() }];
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: ranges.as_ptr() },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR::default() },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let mut sig: Option<ID3DBlob> = None;
        D3D12SerializeRootSignature(
            &D3D12_ROOT_SIGNATURE_DESC { NumParameters: 2, pParameters: params.as_ptr(), ..Default::default() },
            D3D_ROOT_SIGNATURE_VERSION_1, &mut sig, None,
        ).unwrap();
        let sig = sig.unwrap();
        let root: ID3D12RootSignature = dev
            .CreateRootSignature(0, std::slice::from_raw_parts(sig.GetBufferPointer().cast(), sig.GetBufferSize())).unwrap();
        let pso = dev.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.GetBufferPointer(), BytecodeLength: cs.GetBufferSize() },
            ..Default::default()
        }).unwrap();
        let out = buffer(&dev, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON);
        let back = buffer(&dev, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        let (cpu, gpu) = (heap(D3D12_DESCRIPTOR_HEAP_FLAG_NONE), heap(D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE));
        Game { cpu, gpu, dev, root, pso, out, back }
    }

    /// A new phone screen (the phone opened again), filled with one colour by the "game".
    unsafe fn open_phone(&self, colour: [f32; 4]) -> ID3D12Resource {
        let mut t: Option<ID3D12Resource> = None;
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: W as u64, Height: H, DepthOrArraySize: 1, MipLevels: 1,
            Format: FORMAT, SampleDesc: ONE, Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default()
        };
        self.dev.CreateCommittedResource(&heap_props(D3D12_HEAP_TYPE_DEFAULT), D3D12_HEAP_FLAG_NONE, &desc,
            D3D12_RESOURCE_STATE_RENDER_TARGET, None, &mut t).unwrap();
        let t = t.unwrap();
        let rtv: ID3D12DescriptorHeap = self.dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 1, ..Default::default()
        }).unwrap();
        let h = rtv.GetCPUDescriptorHandleForHeapStart();
        self.dev.CreateRenderTargetView(&t, None, h);
        self.run(|list| {
            list.ClearRenderTargetView(h, &colour, None);
            barrier(list, &t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COMMON);
        });
        self.dev.CreateShaderResourceView(&t, None, self.cpu.GetCPUDescriptorHandleForHeapStart());
        t
    }

    unsafe fn run(&self, f: impl FnOnce(&ID3D12GraphicsCommandList)) {
        let q: ID3D12CommandQueue = self.dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default()).unwrap();
        let a: ID3D12CommandAllocator = self.dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let l: ID3D12GraphicsCommandList = self.dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, None).unwrap();
        f(&l);
        l.Close().unwrap();
        q.ExecuteCommandLists(&[Some(l.cast().unwrap())]);
        let fence: ID3D12Fence = self.dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        q.Signal(&fence, 1).unwrap();
        while fence.GetCompletedValue() < 1 {
            std::thread::yield_now();
        }
    }

    /// One frame: the view is copied where shaders read (as the game does), then sampled.
    unsafe fn frame(&self, copy: bool) -> [u32; 4] {
        let shader_side = self.gpu.GetCPUDescriptorHandleForHeapStart();
        if copy {
            self.dev.CopyDescriptorsSimple(1, shader_side, self.cpu.GetCPUDescriptorHandleForHeapStart(), D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        }
        self.run(|l| {
            barrier(l, &self.out, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            l.SetDescriptorHeaps(&[Some(self.gpu.clone())]);
            l.SetComputeRootSignature(&self.root);
            l.SetPipelineState(&self.pso);
            l.SetComputeRootDescriptorTable(0, self.gpu.GetGPUDescriptorHandleForHeapStart());
            l.SetComputeRootUnorderedAccessView(1, self.out.GetGPUVirtualAddress());
            l.Dispatch(1, 1, 1);
            barrier(l, &self.out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
            l.CopyResource(&self.back, &self.out);
            barrier(l, &self.out, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON);
        });
        let mut p = std::ptr::null_mut();
        self.back.Map(0, None, Some(&mut p)).unwrap();
        let v = *p.cast::<[u32; 4]>();
        self.back.Unmap(0, None);
        v
    }
}

#[test]
fn replaces_the_phone_screen_on_a_real_gpu() {
    unsafe {
        let game = Game::new();
        install().expect("install");
        install().expect("a second call does nothing");
        const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
        let plain = |c: [u8; 4]| -> Vec<u8> { c.repeat((W * H) as usize) };
        let (red, blue) = (plain([255, 0, 0, 255]), plain([0, 0, 255, 255]));
        let mut h = Handset::default();
        assert_eq!(h.show(Some(&red)), Ok(false), "no phone yet");
        let first = game.open_phone(GREEN);
        assert_eq!(game.frame(true), [0, 255, 0, 255], "the game's own screen");
        assert_eq!(h.show(Some(&red)), Ok(true));
        assert_eq!(game.frame(false), [255, 0, 0, 255], "views already in place show ours");
        assert_eq!(game.frame(true), [255, 0, 0, 255], "and the next copies too");
        assert_eq!(h.show(Some(&blue)), Ok(true));
        assert_eq!(game.frame(false), [0, 0, 255, 255], "a new picture needs no new view");
        // the phone closed and opened again: another texture, found again
        let second = game.open_phone(GREEN);
        assert_ne!(first.as_raw(), second.as_raw());
        assert_eq!(game.frame(true), [0, 255, 0, 255], "the new screen is the game's until the next pass");
        assert_eq!(h.show(None), Ok(true));
        assert_eq!(game.frame(true), [0, 0, 255, 255], "then the last picture is on it");
        h.hide();
        assert_eq!(game.frame(false), [0, 255, 0, 255], "the game's screen is given back");
        // another view in the same place is never mistaken for the phone
        assert_eq!(h.show(None), Ok(true));
        game.dev.CreateShaderResourceView(None, Some(&our_view()), game.cpu.GetCPUDescriptorHandleForHeapStart());
        assert_eq!(game.frame(true), [0, 0, 0, 0], "an empty view stays empty");
        h.hide();
        // 60 reopenings: the textures the game let go of do not pile up
        drop((first, second));
        for _ in 0..60 {
            drop(game.open_phone(GREEN));
            game.frame(true);
        }
        assert!(known().screens.len() <= 3, "{} screens kept", known().screens.len());
        let t = Instant::now();
        for _ in 0..50 {
            assert_eq!(h.show(Some(&red)), Ok(true));
        }
        println!("one picture to the graphics card: {:?}", t.elapsed() / 50);
        h.hide();
    }
}
