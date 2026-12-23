//! Drawing with Direct3D 11: one full-screen pixel shader, into the desktop or into memory.

use super::horizon::{self, Layers};
use super::image::Img;
use super::scenes::{Look, Map};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const HORIZON: &str = include_str!("shaders/horizon.hlsl");
const COMMON: &str = include_str!("shaders/common.hlsl");

fn missing() -> Error {
    Error::from(E_POINTER)
}

#[derive(Clone)]
pub struct Device {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub dxgi: IDXGIDevice,
}

impl Device {
    fn new(kind: D3D_DRIVER_TYPE) -> Result<Self> {
        let (mut dev, mut ctx) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )?;
        }
        let (dev, ctx) = (dev.ok_or_else(missing)?, ctx.ok_or_else(missing)?);
        Ok(Self { dxgi: dev.cast()?, dev, ctx })
    }

    /// The graphics chip. Fails when there is none (or only Windows' software stand-in): a wallpaper that moves
    /// would then cost a lot of processor time.
    pub fn hardware() -> Result<Self> {
        let d = Self::new(D3D_DRIVER_TYPE_HARDWARE)?;
        let desc = unsafe { d.dxgi.GetAdapter()?.GetDesc()? };
        if desc.VendorId == 0x1414 && desc.DeviceId == 0x8C {
            return Err(Error::new(E_FAIL, "no graphics chip"));
        }
        Ok(d)
    }

    /// For single pictures: the graphics chip, or the processor where there is none.
    pub fn any() -> Result<Self> {
        Self::hardware().or_else(|_| Self::new(D3D_DRIVER_TYPE_WARP))
    }

    pub fn software() -> Result<Self> {
        Self::new(D3D_DRIVER_TYPE_WARP)
    }

    unsafe fn texture(&self, d: &D3D11_TEXTURE2D_DESC, data: Option<(&[u8], usize)>) -> Result<ID3D11Texture2D> {
        let init = data.map(|(b, pitch)| {
            // the driver reads this many bytes, whatever the slice holds
            assert!(b.len() >= pitch * d.Height as usize);
            D3D11_SUBRESOURCE_DATA { pSysMem: b.as_ptr() as _, SysMemPitch: pitch as u32, SysMemSlicePitch: 0 }
        });
        let mut t = None;
        self.dev.CreateTexture2D(d, init.as_ref().map(|i| i as *const _), Some(&mut t))?;
        t.ok_or_else(missing)
    }

    unsafe fn view(&self, t: &ID3D11Texture2D) -> Result<Option<ID3D11ShaderResourceView>> {
        let mut v = None;
        self.dev.CreateShaderResourceView(t, None, Some(&mut v))?;
        Ok(v)
    }

    /// A picture the shader can read; with `mips`, also shrunken copies for smooth far-away detail.
    unsafe fn picture(&self, w: usize, h: usize, format: DXGI_FORMAT, data: &[u8], bpp: usize, mips: bool) -> View {
        let mut d = desc(w as u32, h as u32, format, D3D11_BIND_SHADER_RESOURCE.0);
        if !mips {
            d.Usage = D3D11_USAGE_IMMUTABLE;
            return self.view(&self.texture(&d, Some((data, w * bpp)))?);
        }
        d.MipLevels = 0;
        d.BindFlags |= D3D11_BIND_RENDER_TARGET.0 as u32;
        d.MiscFlags = D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32;
        let t = self.texture(&d, None)?;
        assert!(data.len() >= w * h * bpp);
        self.ctx.UpdateSubresource(&t, 0, None, data.as_ptr() as _, (w * bpp) as u32, 0);
        let v = self.view(&t)?;
        if let Some(v) = &v {
            self.ctx.GenerateMips(v);
        }
        Ok(v)
    }
}

type View = Result<Option<ID3D11ShaderResourceView>>;

fn desc(w: u32, h: u32, format: DXGI_FORMAT, bind: i32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

unsafe fn compile(src: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut err) = (None, None);
    let r = D3DCompile(
        src.as_ptr() as _,
        src.len(),
        PCSTR::null(),
        None,
        None::<&ID3DInclude>,
        entry,
        target,
        D3DCOMPILE_OPTIMIZATION_LEVEL3,
        0,
        &mut code,
        Some(&mut err),
    );
    let bytes =
        |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec();
    if let Err(e) = r {
        let text = err.map(|b| String::from_utf8_lossy(&bytes(&b)).into_owned()).unwrap_or_default();
        crate::log::note(&format!("shader: {text}"));
        #[cfg(test)]
        eprintln!("{text}");
        return Err(e);
    }
    Ok(bytes(&code.ok_or_else(missing)?))
}

/// What a frame needs besides the time.
enum Motion {
    Disk { o1: [i32; 2], mu: f32 },
    Shader { isz: [f32; 2], map: [f32; 4] },
}

pub struct Gpu {
    device: Device,
    /// The desktop's swap chain; `None` when drawing into memory.
    pub sc: Option<IDXGISwapChain1>,
    rt: ID3D11Texture2D,
    rtv: Option<ID3D11RenderTargetView>,
    vs: Option<ID3D11VertexShader>,
    ps: Option<ID3D11PixelShader>,
    views: [Option<ID3D11ShaderResourceView>; 6],
    sampler: Option<ID3D11SamplerState>,
    constants: Option<ID3D11Buffer>,
    w: u32,
    h: u32,
    motion: Motion,
    soft: Option<Soft>,
}

/// A first pass at a fraction of the size, for light that is soft anyway. The main pass reads it as `SOFT`.
struct Soft {
    ps: Option<ID3D11PixelShader>,
    rtv: Option<ID3D11RenderTargetView>,
    view: Option<ID3D11ShaderResourceView>,
    w: u32,
    h: u32,
}

const CONSTANTS: usize = 16;

impl Gpu {
    unsafe fn build(
        d: &Device,
        (w, h): (u32, u32),
        live: bool,
        src: &str,
        views: [Option<ID3D11ShaderResourceView>; 6],
        edges: [D3D11_TEXTURE_ADDRESS_MODE; 2],
        motion: Motion,
    ) -> Result<Self> {
        let (mut vs, mut ps, mut sampler, mut constants, mut rtv) = (None, None, None, None, None);
        d.dev.CreateVertexShader(&compile(src, s!("vs"), s!("vs_5_0"))?, None, Some(&mut vs))?;
        d.dev.CreatePixelShader(&compile(src, s!("ps"), s!("ps_5_0"))?, None, Some(&mut ps))?;
        let sd = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: edges[0],
            AddressV: edges[1],
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        d.dev.CreateSamplerState(&sd, Some(&mut sampler))?;
        let bd = D3D11_BUFFER_DESC {
            ByteWidth: (CONSTANTS * 4) as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        d.dev.CreateBuffer(&bd, None, Some(&mut constants))?;
        let (sc, rt) = if live {
            let factory: IDXGIFactory2 = d.dxgi.GetAdapter()?.GetParent()?;
            let scd = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let sc = factory.CreateSwapChainForComposition(&d.dev, &scd, None::<&IDXGIOutput>)?;
            let rt = sc.GetBuffer(0)?;
            (Some(sc), rt)
        } else {
            (None, d.texture(&desc(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET.0), None)?)
        };
        d.dev.CreateRenderTargetView(&rt, None, Some(&mut rtv))?;
        Ok(Self { device: d.clone(), sc, rt, rtv, vs, ps, views, sampler, constants, w, h, motion, soft: None })
    }

    /// The black hole's disk.
    pub fn disk(d: &Device, l: &Layers, live: bool) -> Result<Self> {
        unsafe fn plain(d: &Device, w: usize, h: usize, format: DXGI_FORMAT, v: &[u32]) -> View {
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v));
            d.picture(w, h, format, bytes, 4, false)
        }
        let (light, place) = (DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16_UNORM);
        let [sx, sy, sw, sh] = l.s1b;
        unsafe {
            let views = [
                plain(d, l.bw, l.bh, light, &l.base)?,
                plain(d, l.bw, l.bh, light, &l.s0)?,
                plain(d, l.bw, l.bh, place, &l.c0)?,
                plain(d, sw, sh, light, &l.s1)?,
                plain(d, sw, sh, place, &l.c1)?,
                // shrunken copies, so far and thin parts of the disk don't sparkle as they move
                d.picture(horizon::NW, horizon::NH, DXGI_FORMAT_R8G8_UNORM, &l.noise, 2, true)?,
            ];
            let motion = Motion::Disk { o1: [sx as i32, sy as i32], mu: l.mu };
            Self::build(
                d,
                (l.bw as u32, l.bh as u32),
                live,
                HORIZON,
                views,
                [D3D11_TEXTURE_ADDRESS_WRAP, D3D11_TEXTURE_ADDRESS_CLAMP],
                motion,
            )
        }
    }

    /// Any other scene.
    pub fn look(d: &Device, look: &Look, size: (u32, u32), live: bool) -> Result<Self> {
        let mut views: [Option<ID3D11ShaderResourceView>; 6] = Default::default();
        for (v, m) in views.iter_mut().zip(&look.maps) {
            let Map { img, rgba, mips } = m;
            let format = if *rgba { DXGI_FORMAT_R8G8B8A8_UNORM } else { DXGI_FORMAT_B8G8R8A8_UNORM };
            *v = unsafe { d.picture(img.w, img.h, format, &img.px, 4, *mips)? };
        }
        // a picture covers the screen, cropped evenly if the shapes differ
        let (w, h) = (size.0 as f32, size.1 as f32);
        let (iw, ih) = look.maps.first().map_or((w, h), |m| (m.img.w as f32, m.img.h as f32));
        let k = (w / iw).max(h / ih);
        let map = [1.0 / k, 1.0 / k, (iw - w / k) / 2.0, (ih - h / k) / 2.0];
        let src = format!("{COMMON}\n#line 1 \"scene\"\n{}", look.shader);
        let motion = Motion::Shader { isz: [iw, ih], map };
        unsafe {
            let edges = if look.mirror { D3D11_TEXTURE_ADDRESS_MIRROR } else { D3D11_TEXTURE_ADDRESS_WRAP };
            let mut g = Self::build(d, size, live, &src, views, [edges; 2], motion)?;
            if look.soft > 0 {
                let (w, h) = (size.0.div_ceil(look.soft), size.1.div_ceil(look.soft));
                let bind = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0;
                let mut td = desc(w, h, DXGI_FORMAT_R11G11B10_FLOAT, bind);
                td.MipLevels = 6;
                td.MiscFlags = D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32;
                let t = d.texture(&td, None)?;
                let (mut ps, mut rtv) = (None, None);
                d.dev.CreatePixelShader(&compile(&src, s!("soft"), s!("ps_5_0"))?, None, Some(&mut ps))?;
                d.dev.CreateRenderTargetView(&t, None, Some(&mut rtv))?;
                g.soft = Some(Soft { ps, rtv, view: d.view(&t)?, w, h });
            }
            Ok(g)
        }
    }

    fn numbers(&self, t: f64) -> [u32; CONSTANTS] {
        let mut out = [0u32; CONSTANTS];
        let mut put = |v: &[f32]| out.iter_mut().zip(v).for_each(|(o, x)| *o = x.to_bits());
        match &self.motion {
            Motion::Disk { o1, mu } => {
                let f = horizon::flow(t);
                put(&[
                    f.ta,
                    f.tb,
                    f.wa,
                    f.wb,
                    f.oa,
                    f.ob,
                    horizon::OMEGA0,
                    *mu,
                    horizon::zmin(),
                    horizon::zscale(),
                    horizon::ZK,
                    horizon::RMAX,
                ]);
                out[12] = o1[0] as u32;
                out[13] = o1[1] as u32;
            }
            // the time starts again every two hours, before it gets too coarse for a 32-bit number
            Motion::Shader { isz, map } => put(&[
                (t % 7200.0) as f32,
                self.w as f32,
                self.h as f32,
                0.0,
                isz[0],
                isz[1],
                0.0,
                0.0,
                map[0],
                map[1],
                map[2],
                map[3],
            ]),
        }
        out
    }

    pub fn frame(&self, t: f64) -> Result<()> {
        let c = &self.device.ctx;
        let numbers = self.numbers(t);
        let view =
            |w: u32, h: u32| D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() };
        unsafe {
            c.UpdateSubresource(self.constants.as_ref().ok_or_else(missing)?, 0, None, numbers.as_ptr() as _, 0, 0);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.IASetInputLayout(None);
            c.VSSetShader(self.vs.as_ref(), None);
            c.PSSetShaderResources(0, Some(&self.views));
            c.PSSetSamplers(0, Some(std::slice::from_ref(&self.sampler)));
            c.PSSetConstantBuffers(0, Some(std::slice::from_ref(&self.constants)));
            if let Some(s) = &self.soft {
                c.PSSetShaderResources(5, Some(&[None]));
                c.OMSetRenderTargets(Some(std::slice::from_ref(&s.rtv)), None);
                c.RSSetViewports(Some(&[view(s.w, s.h)]));
                c.PSSetShader(s.ps.as_ref(), None);
                c.Draw(3, 0);
                c.OMSetRenderTargets(None, None);
                c.PSSetShaderResources(5, Some(std::slice::from_ref(&s.view)));
                if let Some(v) = &s.view {
                    c.GenerateMips(v);
                }
            }
            c.OMSetRenderTargets(Some(std::slice::from_ref(&self.rtv)), None);
            c.RSSetViewports(Some(&[view(self.w, self.h)]));
            c.PSSetShader(self.ps.as_ref(), None);
            c.Draw(3, 0);
            match &self.sc {
                Some(sc) => sc.Present(1, DXGI_PRESENT(0)).ok(),
                None => Ok(()),
            }
        }
    }

    /// Copy what was drawn back to memory. Also waits until the drawing is finished.
    pub fn read(&self) -> Result<Img> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut img = Img::new(w, h);
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            self.rt.GetDesc(&mut d);
            d.Usage = D3D11_USAGE_STAGING;
            d.BindFlags = 0;
            d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let copy = self.device.texture(&d, None)?;
            let c = &self.device.ctx;
            c.CopyResource(&copy, &self.rt);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            c.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for (y, row) in img.px.chunks_exact_mut(w * 4).enumerate() {
                let from = (m.pData as *const u8).add(y * m.RowPitch as usize);
                row.copy_from_slice(std::slice::from_raw_parts(from, w * 4));
            }
            c.Unmap(&copy, 0);
        }
        Ok(img)
    }
}
