//! Driver-only CUDA backend. Each synchronous operation binds and restores the
//! calling Rayon thread's context. The parent mutex protects the shared buffers.
use super::*;
api! { "nvcuda.dll";
cuInit(u32)->i32;
cuDeviceGet(*mut i32,i32)->i32;
cuDeviceGetName(*mut u8,i32,i32)->i32;
cuDevicePrimaryCtxRetain(*mut H,i32)->i32;
cuDevicePrimaryCtxRelease_v2(i32)->i32;
cuCtxPushCurrent_v2(H)->i32;
cuCtxPopCurrent_v2(*mut H)->i32;
cuModuleLoadData(*mut H,*const u8)->i32;
cuModuleGetFunction(*mut H,H,*const u8)->i32;
cuModuleUnload(H)->i32;
cuMemAlloc_v2(*mut u64,H)->i32;
cuMemFree_v2(u64)->i32;
cuMemcpyHtoD_v2(u64,*const u8,H)->i32;
cuMemcpyDtoH_v2(*mut u8,u64,H)->i32;
cuLaunchKernel(H,u32,u32,u32,u32,u32,u32,u32,H,*mut *mut c_void,H)->i32;
}
pub(crate) struct Cuda {
    a: Api,
    device: i32,
    ctx: H,
    module: H,
    k: H,
    src: u64,
    dst: u64,
    capacity: usize,
    pub name: String,
}
struct Binding(unsafe extern "system" fn(*mut H) -> i32);
impl Drop for Binding {
    fn drop(&mut self) {
        unsafe {
            (self.0)(&mut 0);
        }
    }
}
impl Cuda {
    fn bind(&self) -> Option<Binding> {
        (unsafe { (self.a.cuCtxPushCurrent_v2)(self.ctx) } == 0)
            .then(|| Binding(self.a.cuCtxPopCurrent_v2))
    }
    pub fn new(o: &Options) -> Option<Self> {
        let a = Api::load()?;
        let mut device = 0;
        let mut ctx = 0;
        let mut name = [0; 256];
        unsafe {
            if (a.cuInit)(0) != 0
                || (a.cuDeviceGet)(&mut device, 0) != 0
                || (a.cuDeviceGetName)(name.as_mut_ptr(), 256, device) != 0
                || (a.cuDevicePrimaryCtxRetain)(&mut ctx, device) != 0
            {
                return None;
            }
            let mut g = Self {
                a,
                device,
                ctx,
                module: 0,
                k: 0,
                src: 0,
                dst: 0,
                capacity: (o.tile_size as usize * o.metatile as usize + 16).pow(2),
                name: format!(
                    "CUDA · {}",
                    CStr::from_bytes_until_nul(&name).ok()?.to_string_lossy()
                ),
            };
            let _bound = g.bind()?;
            let ptx = concat!(include_str!("sample.ptx"), "\0");
            if (g.a.cuModuleLoadData)(&mut g.module, ptx.as_ptr()) != 0
                || (g.a.cuModuleGetFunction)(&mut g.k, g.module, c"bilinear".as_ptr().cast()) != 0
                || (g.a.cuMemAlloc_v2)(&mut g.src, 3 * g.capacity) != 0
                || (g.a.cuMemAlloc_v2)(&mut g.dst, 4 * g.capacity) != 0
            {
                return None;
            }
            Some(g)
        }
    }
    pub fn execute(
        &mut self,
        data: &[u8],
        mut dims: [i32; 2],
        mut params: [f64; 4],
        out: &mut RgbaImage,
    ) -> Option<()> {
        let _bound = self.bind()?;
        let mut shape = [out.width(), out.height()];
        let len = out.as_raw().len();
        if data.len() > 3 * self.capacity || len > 4 * self.capacity {
            return None;
        }
        let mut args = [
            std::ptr::addr_of_mut!(self.src).cast(),
            std::ptr::addr_of_mut!(self.dst).cast(),
            dims.as_mut_ptr().cast(),
            shape.as_mut_ptr().cast(),
            params.as_mut_ptr().cast(),
        ];
        unsafe {
            if (self.a.cuMemcpyHtoD_v2)(self.src, data.as_ptr(), data.len()) != 0
                || (self.a.cuLaunchKernel)(
                    self.k,
                    shape[0].div_ceil(32),
                    shape[1].div_ceil(8),
                    1,
                    32,
                    8,
                    1,
                    0,
                    0,
                    args.as_mut_ptr(),
                    0,
                ) != 0
                || (self.a.cuMemcpyDtoH_v2)(out.as_mut_ptr(), self.dst, len) != 0
            {
                return None;
            }
        }
        Some(())
    }
}
impl Drop for Cuda {
    fn drop(&mut self) {
        unsafe {
            if let Some(_bound) = self.bind() {
                if self.src != 0 {
                    (self.a.cuMemFree_v2)(self.src);
                }
                if self.dst != 0 {
                    (self.a.cuMemFree_v2)(self.dst);
                }
                if self.module != 0 {
                    (self.a.cuModuleUnload)(self.module);
                }
            }
            (self.a.cuDevicePrimaryCtxRelease_v2)(self.device);
        }
    }
}
