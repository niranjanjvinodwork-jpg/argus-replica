use crate::model::{
    ConnectionEntry, FileLockEntry, PriorityLevel, ProcessEntry, ServiceEntry, StartupEntry,
    collect_process_tree_pids,
};
use std::collections::HashMap;
use std::path::Path;

/// End a single process by PID.
pub fn kill_process(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_TERMINATE, TerminateProcess,
        };
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if handle.is_null() {
                return Err(format!("Access denied opening PID {pid}"));
            }
            let ok = TerminateProcess(handle, 1);
            CloseHandle(handle);
            if ok == 0 {
                Err(format!("Failed to terminate PID {pid}"))
            } else {
                Ok(())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let status = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Failed to terminate PID {pid}"))
        }
    }
}

/// End a process and all descendant processes (children first).
pub fn kill_process_tree(root_pid: u32, processes: &[ProcessEntry]) -> Result<usize, String> {
    let pids = collect_process_tree_pids(root_pid, processes);
    let mut killed = 0usize;
    let mut last_err = None;
    for pid in pids {
        match kill_process(pid) {
            Ok(()) => killed += 1,
            Err(e) => last_err = Some(e),
        }
    }
    if killed == 0 {
        Err(last_err.unwrap_or_else(|| format!("No process killed for PID {root_pid}")))
    } else {
        Ok(killed)
    }
}

/// Set CPU scheduling priority on a process.
pub fn set_priority(pid: u32, level: PriorityLevel) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
            IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, OpenProcess, PROCESS_SET_INFORMATION,
            SetPriorityClass,
        };
        let class = match level {
            PriorityLevel::Idle => IDLE_PRIORITY_CLASS,
            PriorityLevel::BelowNormal => BELOW_NORMAL_PRIORITY_CLASS,
            PriorityLevel::Normal => NORMAL_PRIORITY_CLASS,
            PriorityLevel::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
            PriorityLevel::High => HIGH_PRIORITY_CLASS,
        };
        unsafe {
            let handle = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if handle.is_null() {
                return Err(format!("Access denied setting priority for PID {pid}"));
            }
            let ok = SetPriorityClass(handle, class);
            CloseHandle(handle);
            if ok == 0 {
                Err(format!("Failed to set priority for PID {pid}"))
            } else {
                Ok(())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let nice = match level {
            PriorityLevel::Idle => "19",
            PriorityLevel::BelowNormal => "10",
            PriorityLevel::Normal => "0",
            PriorityLevel::AboveNormal => "-5",
            PriorityLevel::High => "-10",
        };
        let status = std::process::Command::new("renice")
            .args(["-n", nice, "-p", &pid.to_string()])
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "Could not renice PID {pid} (may require elevated rights)"
            ))
        }
    }
}

/// Toggle Windows Efficiency Mode (EcoQoS power throttling + low priority).
pub fn set_efficiency_mode(pid: u32, enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
            PROCESS_SET_INFORMATION, ProcessPowerThrottling, SetProcessInformation,
        };
        let mut state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if enable {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        unsafe {
            let handle = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if handle.is_null() {
                return Err(format!(
                    "Access denied toggling Efficiency Mode for PID {pid}"
                ));
            }
            let ok = SetProcessInformation(
                handle,
                ProcessPowerThrottling,
                (&mut state as *mut PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            CloseHandle(handle);
            if ok == 0 {
                return Err(format!("Failed to update Efficiency Mode for PID {pid}"));
            }
        }
        if enable {
            let _ = set_priority(pid, PriorityLevel::Idle);
        } else {
            let _ = set_priority(pid, PriorityLevel::Normal);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        set_priority(
            pid,
            if enable {
                PriorityLevel::Idle
            } else {
                PriorityLevel::Normal
            },
        )
    }
}

/// Query processes holding locks/handles on a file or folder.
pub fn find_file_locks(
    target: &Path,
    #[cfg_attr(windows, allow(unused_variables))] processes: &[ProcessEntry],
) -> Result<Vec<FileLockEntry>, String> {
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::RestartManager::{
            CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
            RmStartSession,
        };
        let mut session = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        let start = unsafe { RmStartSession(&mut session, 0, key.as_mut_ptr()) };
        if start != 0 {
            return Err(format!("RmStartSession failed (error {start})"));
        }
        let result = (|| {
            let wide: Vec<u16> = target
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let ptr = wide.as_ptr();
            let reg = unsafe {
                RmRegisterResources(session, 1, &ptr, 0, std::ptr::null(), 0, std::ptr::null())
            };
            if reg != 0 {
                return Err(format!("RmRegisterResources failed (error {reg})"));
            }
            let mut needed = 0u32;
            let mut count = 0u32;
            let mut reasons = 0u32;
            let first = unsafe {
                RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    std::ptr::null_mut(),
                    &mut reasons,
                )
            };
            if first == 0 && needed == 0 {
                return Ok(Vec::new());
            }
            if needed == 0 {
                return Err(format!("RmGetList failed (error {first})"));
            }
            count = needed;
            let mut apps: Vec<RM_PROCESS_INFO> =
                vec![unsafe { std::mem::zeroed() }; count as usize];
            let second = unsafe {
                RmGetList(
                    session,
                    &mut needed,
                    &mut count,
                    apps.as_mut_ptr(),
                    &mut reasons,
                )
            };
            if second != 0 {
                return Err(format!("RmGetList failed (error {second})"));
            }
            let mut entries = Vec::new();
            for info in apps.into_iter().take(count as usize) {
                let len = info
                    .strAppName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(info.strAppName.len());
                let name = String::from_utf16_lossy(&info.strAppName[..len]);
                entries.push(FileLockEntry {
                    pid: info.Process.dwProcessId,
                    process_name: name,
                    app_type: format!("{:?}", info.ApplicationType),
                    path: target.display().to_string(),
                });
            }
            Ok(entries)
        })();
        unsafe { RmEndSession(session) };
        result
    }
    #[cfg(not(windows))]
    {
        let target_str = target
            .canonicalize()
            .unwrap_or_else(|_| target.to_path_buf())
            .to_string_lossy()
            .to_string();
        let name_map: HashMap<u32, &str> =
            processes.iter().map(|p| (p.pid, p.name.as_str())).collect();
        let mut results = Vec::new();
        let Ok(proc_dir) = std::fs::read_dir("/proc") else {
            return Ok(results);
        };
        for entry in proc_dir.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let fd_dir = entry.path().join("fd");
            let Ok(fds) = std::fs::read_dir(fd_dir) else {
                continue;
            };
            for fd in fds.flatten() {
                if let Ok(link) = std::fs::read_link(fd.path()) {
                    let link_str = link.to_string_lossy();
                    if link_str.starts_with(&target_str) {
                        results.push(FileLockEntry {
                            pid,
                            process_name: name_map
                                .get(&pid)
                                .copied()
                                .unwrap_or("unknown")
                                .to_string(),
                            app_type: "OpenHandle".to_string(),
                            path: link_str.to_string(),
                        });
                        break;
                    }
                }
            }
        }
        Ok(results)
    }
}

/// Enumerate active TCP/UDP network connections and listening ports.
pub fn list_connections(processes: &[ProcessEntry]) -> Vec<ConnectionEntry> {
    let name_map: HashMap<u32, String> =
        processes.iter().map(|p| (p.pid, p.name.clone())).collect();

    #[cfg(windows)]
    {
        use std::net::Ipv4Addr;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
            MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
            UDP_TABLE_OWNER_PID,
        };
        use windows_sys::Win32::Networking::WinSock::AF_INET;

        let mut list = Vec::new();

        let tcp_state = |s: u32| -> &'static str {
            match s {
                1 => "CLOSED",
                2 => "LISTENING",
                3 => "SYN_SENT",
                4 => "SYN_RCVD",
                5 => "ESTABLISHED",
                6 => "FIN_WAIT1",
                7 => "FIN_WAIT2",
                8 => "CLOSE_WAIT",
                9 => "CLOSING",
                10 => "LAST_ACK",
                11 => "TIME_WAIT",
                12 => "DELETE_TCB",
                _ => "UNKNOWN",
            }
        };

        // IPv4 TCP
        let mut size = 0u32;
        unsafe {
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
        }
        if size > 0 {
            let mut buf = vec![0u32; (size as usize).div_ceil(4)];
            let rc = unsafe {
                GetExtendedTcpTable(
                    buf.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    AF_INET as u32,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                )
            };
            if rc == 0 {
                let table = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
                let rows = unsafe {
                    std::slice::from_raw_parts(
                        table.table.as_ptr() as *const MIB_TCPROW_OWNER_PID,
                        table.dwNumEntries as usize,
                    )
                };
                for r in rows {
                    let local_port = u16::from_be(r.dwLocalPort as u16);
                    let remote_port = u16::from_be(r.dwRemotePort as u16);
                    let pid = r.dwOwningPid;
                    list.push(ConnectionEntry {
                        protocol: "TCP".into(),
                        local_addr: Ipv4Addr::from(u32::from_be(r.dwLocalAddr)).to_string(),
                        local_port,
                        remote_addr: Ipv4Addr::from(u32::from_be(r.dwRemoteAddr)).to_string(),
                        remote_port,
                        state: tcp_state(r.dwState).into(),
                        pid: Some(pid),
                        process_name: name_map
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| "System".into()),
                    });
                }
            }
        }

        // IPv4 UDP
        let mut size = 0u32;
        unsafe {
            GetExtendedUdpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                AF_INET as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
        }
        if size > 0 {
            let mut buf = vec![0u32; (size as usize).div_ceil(4)];
            let rc = unsafe {
                GetExtendedUdpTable(
                    buf.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    AF_INET as u32,
                    UDP_TABLE_OWNER_PID,
                    0,
                )
            };
            if rc == 0 {
                let table = unsafe { &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID) };
                let rows = unsafe {
                    std::slice::from_raw_parts(
                        table.table.as_ptr() as *const MIB_UDPROW_OWNER_PID,
                        table.dwNumEntries as usize,
                    )
                };
                for r in rows {
                    let pid = r.dwOwningPid;
                    list.push(ConnectionEntry {
                        protocol: "UDP".into(),
                        local_addr: Ipv4Addr::from(u32::from_be(r.dwLocalAddr)).to_string(),
                        local_port: u16::from_be(r.dwLocalPort as u16),
                        remote_addr: "*".into(),
                        remote_port: 0,
                        state: "OPEN".into(),
                        pid: Some(pid),
                        process_name: name_map
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| "System".into()),
                    });
                }
            }
        }
        list
    }
    #[cfg(not(windows))]
    {
        let mut list = Vec::new();
        let inode_map = build_linux_socket_inode_map(&name_map);
        for (path, proto) in [("/proc/net/tcp", "TCP"), ("/proc/net/udp", "UDP")] {
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            for line in text.lines().skip(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() < 10 {
                    continue;
                }
                let (local_addr, local_port) = parse_proc_addr(cols[1]);
                let (remote_addr, remote_port) = parse_proc_addr(cols[2]);
                let state = if proto == "UDP" {
                    "OPEN"
                } else {
                    match cols[3] {
                        "01" => "ESTABLISHED",
                        "02" => "SYN_SENT",
                        "03" => "SYN_RCVD",
                        "04" => "FIN_WAIT1",
                        "05" => "FIN_WAIT2",
                        "06" => "TIME_WAIT",
                        "07" => "CLOSE",
                        "08" => "CLOSE_WAIT",
                        "09" => "LAST_ACK",
                        "0A" => "LISTENING",
                        "0B" => "CLOSING",
                        _ => "UNKNOWN",
                    }
                };
                let inode = cols[9];
                let (pid, process_name) = inode_map
                    .get(inode)
                    .cloned()
                    .map(|(p, n)| (Some(p), n))
                    .unwrap_or((None, "-".to_string()));
                list.push(ConnectionEntry {
                    protocol: proto.to_string(),
                    local_addr,
                    local_port,
                    remote_addr,
                    remote_port,
                    state: state.to_string(),
                    pid,
                    process_name,
                });
            }
        }
        list
    }
}

#[cfg(not(windows))]
fn parse_proc_addr(raw: &str) -> (String, u16) {
    let Some((ip_hex, port_hex)) = raw.split_once(':') else {
        return ("0.0.0.0".into(), 0);
    };
    let port = u16::from_str_radix(port_hex, 16).unwrap_or(0);
    if ip_hex.len() == 8
        && let Ok(val) = u32::from_str_radix(ip_hex, 16)
    {
        let b = val.to_le_bytes();
        return (format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]), port);
    }
    (ip_hex.to_string(), port)
}

#[cfg(not(windows))]
fn build_linux_socket_inode_map(name_map: &HashMap<u32, String>) -> HashMap<String, (u32, String)> {
    let mut map = HashMap::new();
    let Ok(proc_dir) = std::fs::read_dir("/proc") else {
        return map;
    };
    for entry in proc_dir.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        let pname = name_map
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| pid.to_string());
        for fd in fds.flatten() {
            if let Ok(link) = std::fs::read_link(fd.path()) {
                let s = link.to_string_lossy();
                if let Some(rest) = s.strip_prefix("socket:[").and_then(|x| x.strip_suffix(']')) {
                    map.insert(rest.to_string(), (pid, pname.clone()));
                }
            }
        }
    }
    map
}

/// Enumerate system services (Windows SCM on Windows; systemd fallback on Linux).
pub fn list_services() -> Vec<ServiceEntry> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Services::{
            CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW,
            OpenSCManagerW, SC_ENUM_PROCESS_INFO, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_STATE_ALL,
            SERVICE_WIN32,
        };
        let mut out = Vec::new();
        unsafe {
            let scm = OpenSCManagerW(
                std::ptr::null(),
                std::ptr::null(),
                SC_MANAGER_ENUMERATE_SERVICE,
            );
            if scm.is_null() {
                return out;
            }
            let mut needed = 0u32;
            let mut count = 0u32;
            let mut resume = 0u32;
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                std::ptr::null_mut(),
                0,
                &mut needed,
                &mut count,
                &mut resume,
                std::ptr::null(),
            );
            if needed > 0 {
                let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
                let ok = EnumServicesStatusExW(
                    scm,
                    SC_ENUM_PROCESS_INFO,
                    SERVICE_WIN32,
                    SERVICE_STATE_ALL,
                    buf.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                    &mut count,
                    &mut resume,
                    std::ptr::null(),
                );
                if ok != 0 {
                    let slice = std::slice::from_raw_parts(
                        buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
                        count as usize,
                    );
                    for item in slice {
                        let name = read_wide(item.lpServiceName);
                        let display = read_wide(item.lpDisplayName);
                        let status = match item.ServiceStatusProcess.dwCurrentState {
                            1 => "Stopped",
                            2 => "Starting",
                            3 => "Stopping",
                            4 => "Running",
                            7 => "Paused",
                            _ => "Unknown",
                        };
                        let pid = if item.ServiceStatusProcess.dwProcessId > 0 {
                            Some(item.ServiceStatusProcess.dwProcessId)
                        } else {
                            None
                        };
                        out.push(ServiceEntry {
                            name,
                            display_name: display,
                            status: status.into(),
                            startup_type: "Windows".into(),
                            pid,
                        });
                    }
                }
            }
            CloseServiceHandle(scm);
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }
    #[cfg(not(windows))]
    {
        let Ok(output) = std::process::Command::new("systemctl")
            .args([
                "list-units",
                "--type=service",
                "--all",
                "--no-pager",
                "--plain",
            ])
            .output()
        else {
            return Vec::new();
        };
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let name = parts.next()?;
                if !name.ends_with(".service") {
                    return None;
                }
                let _load = parts.next()?;
                let active = parts.next()?;
                let _sub = parts.next()?;
                let desc = parts.collect::<Vec<_>>().join(" ");
                Some(ServiceEntry {
                    name: name.to_string(),
                    display_name: desc,
                    status: if active == "active" {
                        "Running"
                    } else {
                        active
                    }
                    .to_string(),
                    startup_type: "systemd".to_string(),
                    pid: None,
                })
            })
            .collect()
    }
}

/// Enumerate startup items with their real Windows Task Manager enabled/disabled state.
pub fn list_startup_apps() -> Vec<StartupEntry> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumValueW,
            RegOpenKeyExW,
        };
        let mut out = Vec::new();
        let keys: [(HKEY, &str, &str, &str); 2] = [
            (
                HKEY_CURRENT_USER,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
                "HKCU\\Run",
            ),
            (
                HKEY_LOCAL_MACHINE,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
                "HKLM\\Run",
            ),
        ];
        for (root, subkey, approved_key, label) in keys {
            let approved = read_startup_approved_map(root, approved_key);
            let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ, &mut hkey) };
            if rc != 0 {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let mut data_buf = [0u8; 1024];
                let mut data_len = data_buf.len() as u32;
                let mut kind = 0u32;
                let rc = unsafe {
                    RegEnumValueW(
                        hkey,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        &mut kind,
                        data_buf.as_mut_ptr(),
                        &mut data_len,
                    )
                };
                if rc != 0 {
                    break;
                }
                idx += 1;
                // Only decode REG_SZ (1) and REG_EXPAND_SZ (2) string entries.
                if kind != 1 && kind != 2 {
                    continue;
                }
                let name_take = (name_len as usize).min(name_buf.len());
                let data_take = (data_len as usize).min(data_buf.len());
                let name = String::from_utf16_lossy(&name_buf[..name_take]);
                let words: Vec<u16> = data_buf[..data_take]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
                let command = String::from_utf16_lossy(&words[..end]);
                let enabled = approved
                    .get(&name.to_ascii_lowercase())
                    .copied()
                    .unwrap_or(true);
                out.push(StartupEntry {
                    name,
                    command,
                    location: label.to_string(),
                    enabled,
                });
            }
            unsafe { RegCloseKey(hkey) };
        }
        out
    }
    #[cfg(not(windows))]
    {
        let mut out = Vec::new();
        if let Some(cfg) = dirs::config_dir() {
            let dir = cfg.join("autostart");
            if let Ok(entries) = std::fs::read_dir(dir) {
                for e in entries.flatten() {
                    if let Ok(text) = std::fs::read_to_string(e.path()) {
                        let name = text
                            .lines()
                            .find_map(|l| l.strip_prefix("Name="))
                            .unwrap_or("Startup item")
                            .to_string();
                        let command = text
                            .lines()
                            .find_map(|l| l.strip_prefix("Exec="))
                            .unwrap_or("")
                            .to_string();
                        let hidden = text.lines().any(|l| l == "Hidden=true");
                        out.push(StartupEntry {
                            name,
                            command,
                            location: "~/.config/autostart".into(),
                            enabled: !hidden,
                        });
                    }
                }
            }
        }
        out
    }
}

/// Enable or disable a startup entry in-place (synced with Windows Task Manager).
pub fn set_startup_enabled(entry: &StartupEntry, enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_BINARY,
            RegCloseKey, RegCreateKeyExW, RegSetValueExW,
        };
        let root: HKEY = if entry.location.eq_ignore_ascii_case("HKLM\\Run") {
            HKEY_LOCAL_MACHINE
        } else {
            HKEY_CURRENT_USER
        };
        let subkey = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
        let wide_key: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
        let wide_name: Vec<u16> = entry.name.encode_utf16().chain(std::iter::once(0)).collect();

        // Windows Task Manager StartupApproved format: 12-byte REG_BINARY.
        // Byte 0: 0x02 = Enabled, 0x03 = Disabled.
        let mut data = [0u8; 12];
        data[0] = if enable { 0x02 } else { 0x03 };

        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = RegCreateKeyExW(
                root,
                wide_key.as_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            );
            if rc != 0 {
                return Err(if entry.location.eq_ignore_ascii_case("HKLM\\Run") {
                    format!("Administrator privileges required to modify {}", entry.name)
                } else {
                    format!("Failed to open StartupApproved key (error {rc})")
                });
            }
            let set_rc = RegSetValueExW(
                hkey,
                wide_name.as_ptr(),
                0,
                REG_BINARY,
                data.as_ptr(),
                data.len() as u32,
            );
            RegCloseKey(hkey);
            if set_rc != 0 {
                Err(format!("Failed to update {} (error {set_rc})", entry.name))
            } else {
                Ok(())
            }
        }
    }
    #[cfg(not(windows))]
    {
        let cfg = dirs::config_dir().ok_or_else(|| "Config directory not found".to_string())?;
        let dir = cfg.join("autostart");
        let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
        for e in entries.flatten() {
            let path = e.path();
            if let Ok(text) = std::fs::read_to_string(&path) {
                let matches = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Name="))
                    .is_some_and(|n| n == entry.name);
                if matches {
                    let target_line = if enable { "Hidden=false" } else { "Hidden=true" };
                    let mut updated = Vec::new();
                    let mut replaced = false;
                    for line in text.lines() {
                        if line.starts_with("Hidden=") {
                            updated.push(target_line);
                            replaced = true;
                        } else {
                            updated.push(line);
                        }
                    }
                    if !replaced {
                        updated.push(target_line);
                    }
                    std::fs::write(&path, format!("{}\n", updated.join("\n")))
                        .map_err(|err| err.to_string())?;
                    return Ok(());
                }
            }
        }
        Err(format!("Autostart entry not found: {}", entry.name))
    }
}

#[cfg(windows)]
fn read_startup_approved_map(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
) -> HashMap<String, bool> {
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, REG_BINARY, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    };
    let mut map = HashMap::new();
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return map;
    }
    let mut idx = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let mut data_buf = [0u8; 32];
        let mut data_len = data_buf.len() as u32;
        let mut kind = 0u32;
        let rc = unsafe {
            RegEnumValueW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                &mut kind,
                data_buf.as_mut_ptr(),
                &mut data_len,
            )
        };
        if rc != 0 {
            break;
        }
        idx += 1;
        if kind == REG_BINARY && data_len >= 1 {
            let name_take = (name_len as usize).min(name_buf.len());
            let name = String::from_utf16_lossy(&name_buf[..name_take]).to_ascii_lowercase();
            // Even status byte (e.g. 0x02, 0x06) means enabled; odd (e.g. 0x03) means disabled.
            let enabled = data_buf[0] % 2 == 0;
            map.insert(name, enabled);
        }
    }
    unsafe { RegCloseKey(hkey) };
    map
}

#[cfg(windows)]
unsafe fn read_wide(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while unsafe { *ptr.add(len) } != 0 {
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf16_lossy(slice)
}
