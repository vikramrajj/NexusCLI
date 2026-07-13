use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use sysinfo::{
    Components, Disks, Networks, System,
};

use crate::format::{format_bytes, format_duration, progress_bar};

#[derive(Debug, Clone, Serialize)]
pub struct SystemSnapshot {
    pub host: String,
    pub kernel: String,
    pub distro: String,
    pub uptime_secs: u64,
    pub uptime: String,
    pub health_score: u8,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub network: NetworkInfo,
    pub top_processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuInfo {
    pub usage: f32,
    pub cores: usize,
    pub load_avg: [f64; 3],
    pub per_core: Vec<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryInfo {
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub used_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskInfo {
    pub mount: String,
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub used_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkInfo {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessInfo {
    pub name: String,
    pub pid: u32,
    pub cpu: f32,
    pub memory: u64,
}

pub fn collect_snapshot() -> SystemSnapshot {
    let mut sys = System::new_all();
    sys.refresh_all();
    std::thread::sleep(Duration::from_millis(200));
    sys.refresh_cpu_all();

    let host = System::host_name().unwrap_or_else(|| "linux".to_string());
    let kernel = System::kernel_version().unwrap_or_else(|| "unknown".to_string());
    let distro = read_distro();
    let uptime_secs = System::uptime();
    let cpu_usage = sys.global_cpu_usage();
    let cores = sys.cpus().len();
    let per_core: Vec<f32> = sys.cpus().iter().map(|c| c.cpu_usage()).collect();
    let load_avg = System::load_average();

    let total_mem = sys.total_memory();
    let used_mem = sys.used_memory();
    let avail_mem = sys.available_memory();
    let mem_pct = if total_mem > 0 {
        (used_mem as f32 / total_mem as f32) * 100.0
    } else {
        0.0
    };

    let disks = Disks::new_with_refreshed_list();
    let disk_info: Vec<DiskInfo> = disks
        .iter()
        .filter(|d| d.mount_point().to_string_lossy() != "/dev")
        .map(|d| {
            let total = d.total_space();
            let free = d.available_space();
            let used = total.saturating_sub(free);
            let pct = if total > 0 {
                (used as f32 / total as f32) * 100.0
            } else {
                0.0
            };
            DiskInfo {
                mount: d.mount_point().to_string_lossy().to_string(),
                total,
                used,
                free,
                used_percent: pct,
            }
        })
        .collect();

    let networks = Networks::new_with_refreshed_list();
    let (rx, tx) = networks.iter().fold((0u64, 0u64), |(rx, tx), (_, data)| {
        (rx + data.total_received(), tx + data.total_transmitted())
    });

    let mut processes: Vec<ProcessInfo> = sys
        .processes()
        .iter()
        .map(|(pid, proc_)| ProcessInfo {
            name: proc_.name().to_string_lossy().to_string(),
            pid: pid.as_u32(),
            cpu: proc_.cpu_usage(),
            memory: proc_.memory(),
        })
        .collect();
    processes.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
    processes.truncate(8);

    let disk_pct = disk_info
        .iter()
        .find(|d| d.mount == "/")
        .map(|d| d.used_percent)
        .unwrap_or(0.0);

    let health = compute_health_score(cpu_usage, mem_pct, disk_pct);

    SystemSnapshot {
        host,
        kernel,
        distro,
        uptime_secs,
        uptime: format_duration(uptime_secs),
        health_score: health,
        cpu: CpuInfo {
            usage: cpu_usage,
            cores,
            load_avg: [load_avg.one, load_avg.five, load_avg.fifteen],
            per_core,
        },
        memory: MemoryInfo {
            total: total_mem,
            used: used_mem,
            available: avail_mem,
            used_percent: mem_pct,
        },
        disks: disk_info,
        network: NetworkInfo {
            rx_bytes: rx,
            tx_bytes: tx,
        },
        top_processes: processes,
    }
}

fn read_distro() -> String {
    for path in ["/etc/os-release", "/usr/lib/os-release"] {
        if let Ok(data) = fs::read_to_string(path) {
            for line in data.lines() {
                if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                    return val.trim_matches('"').to_string();
                }
            }
        }
    }
    "Linux".to_string()
}

fn compute_health_score(cpu: f32, mem: f32, disk: f32) -> u8 {
    let cpu_penalty = (cpu / 100.0) * 30.0;
    let mem_penalty = (mem / 100.0) * 30.0;
    let disk_penalty = (disk / 100.0) * 40.0;
    let score = 100.0 - cpu_penalty - mem_penalty - disk_penalty;
    score.clamp(0.0, 100.0) as u8
}

pub fn health_color(score: u8) -> ratatui::style::Color {
    match score {
        80..=100 => ratatui::style::Color::Green,
        50..=79 => ratatui::style::Color::Yellow,
        _ => ratatui::style::Color::Red,
    }
}

pub fn render_status_lines(snap: &SystemSnapshot, width: usize) -> Vec<String> {
    let bar_w = width.min(20);
    let root_disk = snap.disks.iter().find(|d| d.mount == "/");
    let disk_line = root_disk
        .map(|d| {
            format!(
                "Disk {}  {:.1}%  {} free",
                progress_bar(f64::from(d.used_percent), bar_w),
                d.used_percent,
                format_bytes(d.free)
            )
        })
        .unwrap_or_else(|| "Disk N/A".to_string());

    vec![
        format!(
            "Health ● {}  {} · {} · {}",
            snap.health_score, snap.host, snap.distro, snap.kernel
        ),
        format!(
            "CPU  {}  {:.1}%  load {:.2}/{:.2}/{:.2} ({} cores)",
            progress_bar(f64::from(snap.cpu.usage), bar_w),
            snap.cpu.usage,
            snap.cpu.load_avg[0],
            snap.cpu.load_avg[1],
            snap.cpu.load_avg[2],
            snap.cpu.cores
        ),
        format!(
            "RAM  {}  {:.1}%  {} / {}",
            progress_bar(f64::from(snap.memory.used_percent), bar_w),
            snap.memory.used_percent,
            format_bytes(snap.memory.used),
            format_bytes(snap.memory.total)
        ),
        disk_line,
        format!("Uptime {}  |  Net ↓{} ↑{}", snap.uptime, format_bytes(snap.network.rx_bytes), format_bytes(snap.network.tx_bytes)),
    ]
}

/// Read CPU temperature if sensors are available via /sys.
pub fn read_cpu_temp() -> Option<f32> {
    let thermal = PathBuf::from("/sys/class/thermal");
    if let Ok(entries) = fs::read_dir(&thermal) {
        for entry in entries.flatten() {
            let type_path = entry.path().join("type");
            let temp_path = entry.path().join("temp");
            if let (Ok(kind), Ok(raw)) = (fs::read_to_string(&type_path), fs::read_to_string(&temp_path)) {
                if kind.trim() == "x86_pkg_temp" || kind.trim().contains("cpu") {
                    if let Ok(milli) = raw.trim().parse::<f32>() {
                        return Some(milli / 1000.0);
                    }
                }
            }
        }
    }
    None
}

pub fn read_component_temps() -> Vec<(String, f32)> {
    let mut comps = Components::new_with_refreshed_list();
    comps.refresh(false);
    comps
        .iter()
        .filter_map(|c| c.temperature().map(|t| (c.label().to_string(), t)))
        .filter(|(_, t)| *t > 0.0)
        .collect()
}
