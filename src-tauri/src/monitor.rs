//! How busy and how full this computer is. Read-only, so it needs no permission.
use crate::assistant::intent::SystemPart;
use serde::Serialize;
use std::path::Path;
use sysinfo::{Disks, System, MINIMUM_CPU_UPDATE_INTERVAL};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub cpu_percent: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    /// The disk that holds the home folder. Zero when it cannot be found.
    pub disk_free: u64,
    pub disk_total: u64,
    /// Seconds since the computer started.
    pub uptime: u64,
}

/// Takes a fraction of a second, because processor use is measured between two readings.
pub fn read(home: Option<&Path>) -> Result<Stats, String> {
    let failed = |e: sysinfo::Error| format!("I could not read the system: {e}");
    let mut system = System::new().map_err(failed)?;
    system.refresh_cpu_usage();
    std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.refresh_memory();

    // Without disk information the rest is still worth reporting.
    let disks = Disks::new_with_refreshed_list().ok();
    let disk = home.zip(disks.as_ref()).and_then(|(home, disks)| {
        disks
            .iter()
            .filter(|d| home.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
    });
    Ok(Stats {
        cpu_percent: system.global_cpu_usage(),
        memory_used: system.used_memory(),
        memory_total: system.total_memory(),
        disk_free: disk.map_or(0, |d| d.available_space()),
        disk_total: disk.map_or(0, |d| d.total_space()),
        uptime: System::uptime().unwrap_or(0),
    })
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// A sentence that is easy to hear.
pub fn report(part: SystemPart, stats: &Stats) -> String {
    let cpu = format!("Processor at {:.0} percent.", stats.cpu_percent);
    let memory = format!(
        "Memory: {:.1} of {:.1} gigabytes in use.",
        stats.memory_used as f64 / GIB,
        stats.memory_total as f64 / GIB
    );
    let storage = if stats.disk_total == 0 {
        "I could not read the storage.".to_string()
    } else {
        format!(
            "Storage: {:.0} gigabytes free of {:.0}.",
            stats.disk_free as f64 / GIB,
            stats.disk_total as f64 / GIB
        )
    };
    match part {
        SystemPart::Cpu => cpu,
        SystemPart::Memory => memory,
        SystemPart::Storage => storage,
        SystemPart::MemoryAndStorage => format!("{memory} {storage}"),
        SystemPart::All => format!("{cpu} {memory} {storage}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_computer() {
        let stats = read(Some(&std::env::current_dir().unwrap())).unwrap();
        assert!(stats.memory_total >= stats.memory_used && stats.memory_used > 0);
        assert!((0.0..=100.0).contains(&stats.cpu_percent));
        println!("{}", report(SystemPart::All, &stats));
    }
}
