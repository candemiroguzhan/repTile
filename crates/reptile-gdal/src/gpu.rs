//! Optional CUDA and OpenCL backends. Handles stay inside a serialized per-job queue.
use super::*;
use std::ffi::c_void;
type H = usize;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: H, flags: u32) -> H;
    fn GetProcAddress(module: H, name: *const u8) -> *const c_void;
}
macro_rules! api{
 ($dll:literal; $($name:ident($($ty:ty),*)->$ret:ty;)+)=>{
 #[allow(non_snake_case)]
 struct Api{$($name:unsafe extern "system" fn($($ty),*)->$ret,)+}
 impl Api{fn load()->Option<Self>{
 static DLL:std::sync::OnceLock<H>=std::sync::OnceLock::new();
 // Only load from System32. Keep the ICD loader resident for the application lifetime.
 let module=*DLL.get_or_init(||unsafe{LoadLibraryExW(concat!($dll,"\0").encode_utf16().collect::<Vec<_>>().as_ptr(),0,0x800)});
 if module==0{return None}
 Some(Self{$($name:{let p=unsafe{GetProcAddress(module,concat!(stringify!($name),"\0").as_ptr())};if p.is_null(){return None}
 unsafe{std::mem::transmute::<*const c_void,unsafe extern "system" fn($($ty),*)->$ret>(p)}},)+})
 }}
 }
}
#[path = "cuda.rs"]
mod cuda;
api! { "OpenCL.dll";
clGetPlatformIDs(u32,*mut H,*mut u32)->i32;
clGetDeviceIDs(H,u64,u32,*mut H,*mut u32)->i32;
clGetDeviceInfo(H,u32,H,*mut u8,*mut H)->i32;
clCreateContext(H,u32,*const H,H,H,H)->H;
clCreateCommandQueue(H,H,u64,H)->H;
clCreateProgramWithSource(H,u32,*const *const u8,*const H,H)->H;
clBuildProgram(H,u32,*const H,H,H,H)->i32;
clCreateKernel(H,*const u8,H)->H;
clCreateBuffer(H,u64,H,H,H)->H;
clSetKernelArg(H,u32,H,*const c_void)->i32;
clEnqueueWriteBuffer(H,H,u32,H,H,*const u8,u32,H,H)->i32;
clEnqueueReadBuffer(H,H,u32,H,H,*mut u8,u32,H,H)->i32;
clEnqueueNDRangeKernel(H,H,u32,H,*const H,H,u32,H,H)->i32;
clReleaseMemObject(H)->i32;
clReleaseKernel(H)->i32;
clReleaseProgram(H)->i32;
clReleaseCommandQueue(H)->i32;
clReleaseContext(H)->i32;
}
pub enum Gpu {
    Cuda(cuda::Cuda),
    OpenCl(OpenCl),
}
impl Gpu {
    pub fn new(o: &Options) -> Option<Self> {
        if !o.gpu || !matches!(o.mode.as_str(), "image" | "tiles3d") || o.resampling != "bilinear" {
            return None;
        }
        cuda::Cuda::new(o)
            .map(Self::Cuda)
            .or_else(|| OpenCl::new(o).map(Self::OpenCl))
    }
    pub fn name(&self) -> String {
        match self {
            Self::Cuda(c) => c.name.clone(),
            Self::OpenCl(c) => format!("OpenCL · {}", c.name),
        }
    }
    fn execute(
        &mut self,
        data: &[u8],
        dims: [i32; 2],
        params: [f64; 4],
        out: &mut RgbaImage,
    ) -> Option<()> {
        match self {
            Self::Cuda(c) => c.execute(data, dims, params, out),
            Self::OpenCl(c) => c.execute(data, dims, params, out),
        }
    }
}
pub struct OpenCl {
    api: Api,
    ctx: H,
    q: H,
    program: H,
    k: H,
    src: H,
    dst: H,
    capacity: usize,
    pub name: String,
}
impl Drop for OpenCl {
    fn drop(&mut self) {
        let a = &self.api;
        unsafe {
            for b in [self.src, self.dst] {
                if b != 0 {
                    (a.clReleaseMemObject)(b);
                }
            }
            if self.k != 0 {
                (a.clReleaseKernel)(self.k);
            }
            if self.program != 0 {
                (a.clReleaseProgram)(self.program);
            }
            if self.q != 0 {
                (a.clReleaseCommandQueue)(self.q);
            }
            if self.ctx != 0 {
                (a.clReleaseContext)(self.ctx);
            }
        }
    }
}
impl OpenCl {
    pub fn new(o: &Options) -> Option<Self> {
        if !o.gpu || !matches!(o.mode.as_str(), "image" | "tiles3d") || o.resampling != "bilinear" {
            return None;
        }
        let api = Api::load()?;
        let mut platforms = [0; 16];
        let mut n = 0;
        let mut devices = vec![];
        unsafe {
            if (api.clGetPlatformIDs)(16, platforms.as_mut_ptr(), &mut n) != 0 {
                return None;
            }
            for &p in platforms.iter().take(n as usize) {
                let mut dev = [0; 16];
                let mut count = 0;
                if (api.clGetDeviceIDs)(p, 4, 16, dev.as_mut_ptr(), &mut count) != 0 {
                    continue;
                }
                for &id in dev.iter().take(count as usize) {
                    let mut buf = [0; 256];
                    let mut ram = 0u64;
                    if (api.clGetDeviceInfo)(id, 0x102b, 256, buf.as_mut_ptr(), null_mut()) != 0 {
                        continue;
                    }
                    (api.clGetDeviceInfo)(id, 0x101f, 8, (&mut ram as *mut u64).cast(), null_mut());
                    let name = CStr::from_bytes_until_nul(&buf)
                        .ok()?
                        .to_string_lossy()
                        .into_owned();
                    devices.push((name.contains("NVIDIA"), ram, id, name));
                }
            }
            let (_, _, id, name) = devices.into_iter().max()?;
            let mut g = Self {
                api,
                ctx: 0,
                q: 0,
                program: 0,
                k: 0,
                src: 0,
                dst: 0,
                capacity: (o.tile_size as usize * o.metatile as usize + 16).pow(2),
                name,
            };
            let a = &g.api;
            g.ctx = (a.clCreateContext)(0, 1, &id, 0, 0, 0);
            if g.ctx == 0 {
                return None;
            }
            g.q = (a.clCreateCommandQueue)(g.ctx, id, 0, 0);
            if g.q == 0 {
                return None;
            }
            let s = include_bytes!("sample.cl");
            g.program = (a.clCreateProgramWithSource)(g.ctx, 1, &s.as_ptr(), &s.len(), 0);
            if g.program == 0 || (a.clBuildProgram)(g.program, 1, &id, 0, 0, 0) != 0 {
                return None;
            }
            g.k = (a.clCreateKernel)(g.program, c"resample".as_ptr().cast(), 0);
            if g.k == 0 {
                return None;
            }
            g.src = (a.clCreateBuffer)(g.ctx, 4, g.capacity * 3, 0, 0);
            g.dst = (a.clCreateBuffer)(g.ctx, 2, g.capacity * 4, 0, 0);
            if g.src == 0 || g.dst == 0 {
                return None;
            }
            Some(g)
        }
    }
    fn execute(
        &mut self,
        data: &[u8],
        dims: [i32; 2],
        params: [f64; 4],
        out: &mut RgbaImage,
    ) -> Option<()> {
        let size = [out.width() as usize, out.height() as usize];
        if data.len() > self.capacity * 3 || out.len() > self.capacity * 4 {
            return None;
        }
        let a = &self.api;
        // Blocking transfers keep host slices alive through completion.
        unsafe {
            if (a.clEnqueueWriteBuffer)(self.q, self.src, 1, 0, data.len(), data.as_ptr(), 0, 0, 0)
                != 0
            {
                return None;
            }
            for (i, arg) in [&self.src as &dyn Arg, &self.dst, &dims, &params]
                .into_iter()
                .enumerate()
            {
                if (a.clSetKernelArg)(self.k, i as u32, arg.arg_size(), arg.ptr()) != 0 {
                    return None;
                }
            }
            if (a.clEnqueueNDRangeKernel)(self.q, self.k, 2, 0, size.as_ptr(), 0, 0, 0, 0) != 0 {
                return None;
            }
            if (a.clEnqueueReadBuffer)(self.q, self.dst, 1, 0, out.len(), out.as_mut_ptr(), 0, 0, 0)
                != 0
            {
                return None;
            }
        }
        Some(())
    }
}
trait Arg {
    fn arg_size(&self) -> usize;
    fn ptr(&self) -> *const c_void;
}
impl<T: Sized> Arg for T {
    fn arg_size(&self) -> usize {
        std::mem::size_of::<T>()
    }
    fn ptr(&self) -> *const c_void {
        std::ptr::from_ref(self).cast()
    }
}

pub fn sample(
    gpu: &Mutex<Gpu>,
    src: &Dataset,
    b: BoundingBox,
    w: u32,
    h: u32,
    epsg: u32,
) -> Option<RgbaImage> {
    if src.raster_count() != 3
        || (epsg != 0 && src.spatial_ref().ok()?.auth_code().ok()? as u32 != epsg)
    {
        return None;
    }
    let gt = src.geo_transform().ok()?;
    if gt[2] != 0. || gt[4] != 0. || gt[1] <= 0. || gt[5] >= 0. {
        return None;
    }
    let dx = (b[2] - b[0]) / w as f64 / gt[1];
    let dy = (b[1] - b[3]) / h as f64 / gt[5];
    if !(0.0..=1.00000001).contains(&dx) || !(0.0..=1.00000001).contains(&dy) {
        return None;
    }
    let (sx, sy) = src.raster_size();
    let x = (b[0] - gt[0]) / gt[1] + dx * 0.5;
    let y = (b[3] - gt[3]) / gt[5] + dy * 0.5;
    let left = (x - 1.).floor().max(0.) as usize;
    let top = (y - 1.).floor().max(0.) as usize;
    let right = ((x + w as f64 * dx + 1.).ceil() as usize).min(sx);
    let bottom = ((y + h as f64 * dy + 1.).ceil() as usize).min(sy);
    if right <= left || bottom <= top {
        return None;
    }
    let size = (right - left, bottom - top);
    let mut data = Vec::with_capacity(size.0 * size.1 * 3);
    for i in 1..=3 {
        let band = src.rasterband(i).ok()?;
        if !band.mask_flags().ok()?.is_all_valid()
            || band.band_type() != gdal::raster::GdalDataType::UInt8
        {
            return None;
        }
        let window = band
            .read_as::<u8>((left as isize, top as isize), size, size, None)
            .ok()?;
        data.extend_from_slice(window.data());
    }
    let mut out = RgbaImage::new(w, h);
    gpu.lock().ok()?.execute(
        &data,
        [size.0 as i32, size.1 as i32],
        [x - left as f64, y - top as f64, dx, dy],
        &mut out,
    )?;
    Some(out)
}
