use serde::Serialize;
use std::process::Command;

#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalMemoryStatusEx(lpBuffer: *mut MemoryStatusEx) -> i32;
}

#[derive(Clone, Debug, Serialize)]
pub struct Telemetry {
    pub ram_pct: u32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub gpu_temp: String,
    pub gpu_vram: String,
}

pub fn sample() -> Telemetry {
    let mut mem = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let (ram_pct, ram_used_gb, ram_total_gb) = if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
        let gb = 1073741824.0;
        (
            mem.dw_memory_load,
            ((mem.ull_total_phys - mem.ull_avail_phys) as f64 / gb * 10.0).round() / 10.0,
            (mem.ull_total_phys as f64 / gb * 10.0).round() / 10.0,
        )
    } else {
        (0, 0.0, 16.0)
    };

    let (gpu_temp, gpu_vram) = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = Command::new("nvidia-smi")
            .args([
                "--query-gpu=temperature.gpu,memory.used",
                "--format=csv,noheader,nounits",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            let parts: Vec<&str> = s.trim().split(',').map(|x| x.trim()).collect();
            if parts.len() >= 2 {
                (format!("{}°C", parts[0]), format!("{}M", parts[1]))
            } else {
                ("--".into(), "--".into())
            }
        } else {
            ("--".into(), "--".into())
        }
    };

    Telemetry {
        ram_pct,
        ram_used_gb,
        ram_total_gb,
        gpu_temp,
        gpu_vram,
    }
}
