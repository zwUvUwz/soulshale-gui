use std::collections::{HashSet, VecDeque};
use std::time::Instant;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone, Copy)]
pub struct MetricPoint {
    pub elapsed_secs: f64,
    pub cpu_percent: f64,
    pub memory_mib: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct TpsPoint {
    pub elapsed_secs: f64,
    pub tps: f64,
}

pub struct MetricsCollector {
    sys: System,
    cpu_cores: usize,
    history: VecDeque<MetricPoint>,
    tps_history: VecDeque<TpsPoint>,
    max_points: usize,
    started_at: Option<Instant>,
    last_sample: Option<Instant>,
    latest_cpu: f64,
    latest_mem_mib: f64,
    latest_tps: Option<(f32, f32, f32)>,
    child_count: usize,
}

impl MetricsCollector {
    pub fn new(max_points: usize) -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
        let cpu_cores = sys.cpus().len().max(1);
        Self {
            sys,
            cpu_cores,
            history: VecDeque::with_capacity(max_points),
            tps_history: VecDeque::with_capacity(max_points),
            max_points,
            started_at: None,
            last_sample: None,
            latest_cpu: 0.0,
            latest_mem_mib: 0.0,
            latest_tps: None,
            child_count: 0,
        }
    }

    pub fn cpu_cores(&self) -> usize {
        self.cpu_cores
    }

    pub fn mark_started(&mut self) {
        self.started_at = Some(Instant::now());
        self.last_sample = None;
        self.history.clear();
        self.tps_history.clear();
        self.latest_cpu = 0.0;
        self.latest_mem_mib = 0.0;
        self.latest_tps = None;
        self.child_count = 0;
    }

    pub fn mark_stopped(&mut self) {
        self.started_at = None;
        self.latest_cpu = 0.0;
        self.latest_mem_mib = 0.0;
        self.latest_tps = None;
        self.child_count = 0;
    }

    pub fn record_tps(&mut self, tps_5s: f32, tps_1m: f32, tps_5m: f32) {
        self.latest_tps = Some((tps_5s, tps_1m, tps_5m));
        let elapsed = self
            .started_at
            .map(|s| s.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        if self.tps_history.len() >= self.max_points {
            self.tps_history.pop_front();
        }
        self.tps_history.push_back(TpsPoint {
            elapsed_secs: elapsed,
            tps: (tps_5s as f64).clamp(0.0, 20.0),
        });
    }

    pub fn latest_tps(&self) -> Option<(f32, f32, f32)> {
        self.latest_tps
    }

    pub fn tps_history(&self) -> &VecDeque<TpsPoint> {
        &self.tps_history
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0)
    }

    pub fn latest_cpu(&self) -> f64 {
        self.latest_cpu
    }

    pub fn latest_mem_mib(&self) -> f64 {
        self.latest_mem_mib
    }

    pub fn child_count(&self) -> usize {
        self.child_count
    }

    pub fn history(&self) -> &VecDeque<MetricPoint> {
        &self.history
    }

    /// Sample normalized CPU (0..100%) & total RAM (MiB) for Soulshale + descendant processes.
    pub fn sample_if_due(&mut self, root_pid: Option<u32>) {
        let now = Instant::now();
        if let Some(last) = self.last_sample {
            if now.duration_since(last).as_millis() < 1000 {
                return;
            }
        }
        self.last_sample = Some(now);

        let Some(pid_u32) = root_pid else {
            self.latest_cpu = 0.0;
            self.latest_mem_mib = 0.0;
            self.child_count = 0;
            return;
        };

        self.sys.refresh_processes(ProcessesToUpdate::All, true);
        let root = Pid::from_u32(pid_u32);

        let mut tree: HashSet<Pid> = HashSet::new();
        tree.insert(root);
        let mut changed = true;
        while changed {
            changed = false;
            for (pid, proc_) in self.sys.processes() {
                if !tree.contains(pid) {
                    if let Some(parent) = proc_.parent() {
                        if tree.contains(&parent) {
                            tree.insert(*pid);
                            changed = true;
                        }
                    }
                }
            }
        }

        let mut raw_cpu = 0.0_f64;
        let mut total_bytes = 0_u64;
        let mut found = 0_usize;

        for pid in &tree {
            if let Some(proc_) = self.sys.process(*pid) {
                raw_cpu += proc_.cpu_usage() as f64;
                total_bytes = total_bytes.saturating_add(proc_.memory());
                found += 1;
            }
        }

        // Normalize across logical CPU cores so CPU % stays within 0..100%
        let norm_cpu = (raw_cpu / self.cpu_cores as f64).clamp(0.0, 100.0);
        let mem_mib = total_bytes as f64 / (1024.0 * 1024.0);
        self.latest_cpu = norm_cpu;
        self.latest_mem_mib = mem_mib;
        self.child_count = found.saturating_sub(1);

        let elapsed = self
            .started_at
            .map(|s| s.elapsed().as_secs_f64())
            .unwrap_or(0.0);

        if self.history.len() >= self.max_points {
            self.history.pop_front();
        }
        self.history.push_back(MetricPoint {
            elapsed_secs: elapsed,
            cpu_percent: norm_cpu,
            memory_mib: mem_mib,
        });
    }
}

pub fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
