//! Ultra-lightweight background hardware & power telemetry probe.
//! Runs on a single slow background thread (~12s cadence, BELOW_NORMAL priority)
//! so the UI never blocks and CPU overhead stays near 0.0%.

use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PowerStatus {
    pub has_battery: bool,
    pub ac_online: bool,
    pub charging: bool,
    pub charge_percent: Option<u8>,
    pub remaining_secs: Option<u32>,
    pub power_plan: Option<String>,
    pub design_mwh: Option<u32>,
    pub full_charge_mwh: Option<u32>,
    pub charge_rate_mw: Option<i32>,
}

impl PowerStatus {
    pub fn wear_percent(&self) -> Option<f32> {
        let d = self.design_mwh? as f32;
        let f = self.full_charge_mwh? as f32;
        if d <= 0.0 {
            return None;
        }
        Some(((1.0 - (f / d)) * 100.0).clamp(0.0, 100.0))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub power: PowerStatus,
    pub gpu_name: Option<String>,
    pub gpu_vram_mb: Option<u64>,
    pub gpu_driver: Option<String>,
    pub system_model: Option<String>,
    pub os_version: Option<String>,
    pub thermal_sensors: Vec<(String, f32)>,
}

pub struct HardwareProbe {
    shared: Arc<Mutex<HardwareInfo>>,
}

impl HardwareProbe {
    pub fn spawn() -> Self {
        let shared = Arc::new(Mutex::new(HardwareInfo::default()));
        let tx = Arc::clone(&shared);
        std::thread::spawn(move || {
            // Collect static hardware details once.
            let mut info = HardwareInfo::default();
            info.power = read_fast_power_status();
            read_static_hw_details(&mut info);
            if let Ok(mut guard) = tx.lock() {
                *guard = info.clone();
            }

            // Periodically refresh only power/thermal details at a very calm cadence.
            loop {
                std::thread::sleep(Duration::from_secs(12));
                info.power = read_fast_power_status();
                read_dynamic_sensors(&mut info);
                if let Ok(mut guard) = tx.lock() {
                    guard.power = info.power.clone();
                    guard.thermal_sensors = info.thermal_sensors.clone();
                }
            }
        });
        Self { shared }
    }

    pub fn snapshot(&self) -> HardwareInfo {
        self.shared
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
fn read_fast_power_status() -> PowerStatus {
    use std::mem::zeroed;
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut sps: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    let ok = unsafe { GetSystemPowerStatus(&mut sps) };
    if ok == 0 {
        return PowerStatus::default();
    }
    let ac_online = sps.ACLineStatus == 1;
    let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryFlag != 255;
    let charging = (sps.BatteryFlag & 8) != 0;
    let charge_percent = if sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };
    let remaining_secs = if sps.BatteryLifeTime != u32::MAX && sps.BatteryLifeTime > 0 {
        Some(sps.BatteryLifeTime)
    } else {
        None
    };
    PowerStatus {
        has_battery,
        ac_online,
        charging,
        charge_percent,
        remaining_secs,
        ..PowerStatus::default()
    }
}

#[cfg(not(windows))]
fn read_fast_power_status() -> PowerStatus {
    let mut ps = PowerStatus::default();
    if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
        for e in entries.flatten() {
            let p = e.path();
            let t = std::fs::read_to_string(p.join("type"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if t == "Mains" || t == "USB" {
                let online = std::fs::read_to_string(p.join("online")).unwrap_or_default();
                if online.trim() == "1" {
                    ps.ac_online = true;
                }
            } else if t == "Battery" {
                ps.has_battery = true;
                if let Ok(cap) = std::fs::read_to_string(p.join("capacity")) {
                    ps.charge_percent = cap.trim().parse::<u8>().ok();
                }
                let st = std::fs::read_to_string(p.join("status")).unwrap_or_default();
                ps.charging = st.trim().eq_ignore_ascii_case("Charging");
            }
        }
    }
    ps
}

#[cfg(windows)]
fn silent_ps(script: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(windows)]
fn read_static_hw_details(info: &mut HardwareInfo) {
    let script = r#"
$ErrorActionPreference='SilentlyContinue'
$g = Get-CimInstance Win32_VideoController | Select-Object -First 1
$c = Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$o = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
$p = (powercfg /getactivescheme) -replace '.*\((.*)\).*','$1'
$vram = if ($g.AdapterRAM) { [math]::Round($g.AdapterRAM / 1MB) } else { 0 }
"GPU=$($g.Name)"
"VRAM=$vram"
"DRIVER=$($g.DriverVersion)"
"MODEL=$($c.Manufacturer) $($c.Model)"
"OS=$($o.Caption) ($($o.BuildNumber))"
"PLAN=$p"
"#;
    if let Some(out) = silent_ps(script) {
        for line in out.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                match k.trim() {
                    "GPU" => info.gpu_name = Some(val.to_string()),
                    "VRAM" => info.gpu_vram_mb = val.parse::<u64>().ok().filter(|&x| x > 0),
                    "DRIVER" => info.gpu_driver = Some(val.to_string()),
                    "MODEL" => info.system_model = Some(val.to_string()),
                    "OS" => info.os_version = Some(val.to_string()),
                    "PLAN" => info.power.power_plan = Some(val.to_string()),
                    _ => {}
                }
            }
        }
    }
    read_dynamic_sensors(info);
}

#[cfg(windows)]
fn read_dynamic_sensors(info: &mut HardwareInfo) {
    let script = r#"
$ErrorActionPreference='SilentlyContinue'
# 1) Non-admin Windows performance counter thermal zones (Kelvin -> Celsius)
$pz = Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation
foreach ($z in $pz) {
  if ($z.Temperature -gt 280 -and $z.Temperature -lt 400) {
    $c = [math]::Round($z.Temperature - 273.15, 1)
    "TEMP=$($z.Name)|$c"
  }
}
# 2) ACPI WMI thermal zones (requires admin / firmware support; tenths of Kelvin)
$t = Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature
foreach ($z in $t) {
  if ($z.CurrentTemperature -gt 2800 -and $z.CurrentTemperature -lt 4000) {
    $c = [math]::Round(($z.CurrentTemperature / 10.0) - 273.15, 1)
    "TEMP=$($z.InstanceName)|$c"
  }
}
# 3) LibreHardwareMonitor / OpenHardwareMonitor WMI sensors (real CPU die temp on Ryzen/Intel)
foreach ($ns in @('root/LibreHardwareMonitor', 'root/OpenHardwareMonitor')) {
  $ls = Get-CimInstance -Namespace $ns -ClassName Sensor -Filter "SensorType='Temperature'"
  foreach ($s in $ls) {
    if ($s.Value -gt 15 -and $s.Value -lt 125) {
      $c = [math]::Round([double]$s.Value, 1)
      "TEMP=$($s.Name)|$c"
    }
  }
}
$b = Get-CimInstance -Namespace root/wmi -ClassName BatteryStatus | Select-Object -First 1
if ($b) {
  if ($b.ChargeRate -gt 0) { "RATE=+$($b.ChargeRate)" }
  elseif ($b.DischargeRate -gt 0) { "RATE=-$($b.DischargeRate)" }
}
$s = Get-CimInstance -Namespace root/wmi -ClassName BatteryStaticData | Select-Object -First 1
$f = Get-CimInstance -Namespace root/wmi -ClassName BatteryFullChargedCapacity | Select-Object -First 1
if ($s.DesignedCapacity -gt 0) { "DESIGN=$($s.DesignedCapacity)" }
if ($f.FullChargedCapacity -gt 0) { "FULL=$($f.FullChargedCapacity)" }
"#;
    let mut sensors: Vec<(String, f32)> = Vec::new();
    if let Some(out) = silent_ps(script) {
        for line in out.lines() {
            if let Some(rest) = line.strip_prefix("TEMP=") {
                if let Some((name, val)) = rest.split_once('|') {
                    if let Ok(c) = val.trim().parse::<f32>() {
                        if (15.0..=125.0).contains(&c) {
                            let label = name
                                .split('\\')
                                .last()
                                .unwrap_or("Thermal")
                                .replace('_', " ");
                            if !sensors.iter().any(|(existing, _)| existing.eq_ignore_ascii_case(&label)) {
                                sensors.push((label, c));
                            }
                        }
                    }
                }
            } else if let Some(v) = line.strip_prefix("RATE=") {
                info.power.charge_rate_mw = v.trim().parse::<i32>().ok();
            } else if let Some(v) = line.strip_prefix("DESIGN=") {
                info.power.design_mwh = v.trim().parse::<u32>().ok();
            } else if let Some(v) = line.strip_prefix("FULL=") {
                info.power.full_charge_mwh = v.trim().parse::<u32>().ok();
            }
        }
    }
    info.thermal_sensors = sensors;
}

#[cfg(not(windows))]
fn read_static_hw_details(_info: &mut HardwareInfo) {}

#[cfg(not(windows))]
fn read_dynamic_sensors(_info: &mut HardwareInfo) {}
