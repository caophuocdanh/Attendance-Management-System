use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct FirewallStatus {
    pub rule_name: String,
    pub port: u16,
    pub is_open: bool,
    pub message: String,
}

pub fn rule_name_for_port(port: u16) -> String {
    format!("Attendance Control Panel TCP {}", port)
}

pub fn build_netsh_add_args(port: u16) -> Vec<String> {
    vec![
        "advfirewall".to_string(),
        "firewall".to_string(),
        "add".to_string(),
        "rule".to_string(),
        format!("name={}", rule_name_for_port(port)),
        "dir=in".to_string(),
        "action=allow".to_string(),
        "protocol=TCP".to_string(),
        format!("localport={}", port),
        "profile=any".to_string(),
    ]
}

pub fn build_netsh_delete_args(port: u16) -> Vec<String> {
    vec![
        "advfirewall".to_string(),
        "firewall".to_string(),
        "delete".to_string(),
        "rule".to_string(),
        format!("name={}", rule_name_for_port(port)),
    ]
}

#[cfg(target_os = "windows")]
pub fn check_port_rule(port: u16) -> FirewallStatus {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let rule_name = rule_name_for_port(port);
    let output = std::process::Command::new("netsh")
        .args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            &format!("name={}", rule_name),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    match output {
        Ok(out) if out.status.success() => FirewallStatus {
            rule_name,
            port,
            is_open: true,
            message: format!("Đã mở Firewall cho cổng TCP {}", port),
        },
        Ok(_) => FirewallStatus {
            rule_name,
            port,
            is_open: false,
            message: format!("Chưa có rule Firewall cho cổng TCP {}", port),
        },
        Err(e) => FirewallStatus {
            rule_name,
            port,
            is_open: false,
            message: format!("Không kiểm tra được Firewall: {}", e),
        },
    }
}

#[cfg(not(target_os = "windows"))]
pub fn check_port_rule(port: u16) -> FirewallStatus {
    FirewallStatus {
        rule_name: rule_name_for_port(port),
        port,
        is_open: true,
        message: "Firewall tự động chỉ áp dụng trên Windows".to_string(),
    }
}

#[cfg(target_os = "windows")]
pub fn ensure_port_allowed(port: u16, elevate_if_needed: bool) -> FirewallStatus {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current = check_port_rule(port);
    if current.is_open {
        return current;
    }

    let args = build_netsh_add_args(port);
    let add_out = std::process::Command::new("netsh")
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(out) = add_out {
        if out.status.success() {
            return check_port_rule(port);
        }
    }

    if !elevate_if_needed {
        return FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: false,
            message: format!(
                "Chưa mở cổng {} (cần quyền Administrator hoặc bấm 'Mở Port Firewall')",
                port
            ),
        };
    }

    let arg_list = format!(
        "advfirewall firewall add rule name=\\\"{}\\\" dir=in action=allow protocol=TCP localport={} profile=any",
        rule_name_for_port(port),
        port
    );
    let ps_cmd = format!(
        "Start-Process -FilePath 'netsh' -ArgumentList '{}' -Verb RunAs -Wait -WindowStyle Hidden",
        arg_list
    );
    let elev_res = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    match elev_res {
        Ok(out) if out.status.success() => {
            let after = check_port_rule(port);
            if after.is_open {
                after
            } else {
                FirewallStatus {
                    rule_name: rule_name_for_port(port),
                    port,
                    is_open: false,
                    message: "Đã chạy lệnh nâng quyền nhưng rule Firewall chưa xuất hiện".to_string(),
                }
            }
        }
        Ok(_) => FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: false,
            message: "Người dùng đã hủy hoặc không cấp quyền Administrator (UAC)".to_string(),
        },
        Err(e) => FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: false,
            message: format!("Lỗi gọi UAC mở Firewall: {}", e),
        },
    }
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_port_allowed(port: u16, _elevate_if_needed: bool) -> FirewallStatus {
    check_port_rule(port)
}

#[cfg(target_os = "windows")]
pub fn remove_port_rule(port: u16, elevate_if_needed: bool) -> FirewallStatus {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current = check_port_rule(port);
    if !current.is_open {
        return current;
    }

    let args = build_netsh_delete_args(port);
    let del_out = std::process::Command::new("netsh")
        .args(&args)
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    if let Ok(out) = del_out {
        if out.status.success() {
            return check_port_rule(port);
        }
    }

    if !elevate_if_needed {
        return FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: true,
            message: format!("Không thể đóng cổng {} (cần quyền Administrator)", port),
        };
    }

    let arg_list = format!(
        "advfirewall firewall delete rule name=\\\"{}\\\"",
        rule_name_for_port(port)
    );
    let ps_cmd = format!(
        "Start-Process -FilePath 'netsh' -ArgumentList '{}' -Verb RunAs -Wait -WindowStyle Hidden",
        arg_list
    );
    let elev_res = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    match elev_res {
        Ok(out) if out.status.success() => check_port_rule(port),
        Ok(_) => FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: true,
            message: "Người dùng đã hủy hoặc không cấp quyền Administrator (UAC)".to_string(),
        },
        Err(e) => FirewallStatus {
            rule_name: rule_name_for_port(port),
            port,
            is_open: true,
            message: format!("Lỗi gọi UAC đóng Firewall: {}", e),
        },
    }
}

#[cfg(not(target_os = "windows"))]
pub fn remove_port_rule(port: u16, _elevate_if_needed: bool) -> FirewallStatus {
    check_port_rule(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_firewall_rule_name_and_args() {
        assert_eq!(rule_name_for_port(8080), "Attendance Control Panel TCP 8080");
        let args = build_netsh_add_args(9090);
        assert!(args.contains(&"localport=9090".to_string()));
        assert!(args.contains(&"protocol=TCP".to_string()));
        assert!(args.contains(&"dir=in".to_string()));
        assert!(args.contains(&"action=allow".to_string()));

        let del_args = build_netsh_delete_args(9090);
        assert!(del_args.contains(&"delete".to_string()));
        assert!(del_args.contains(&"name=Attendance Control Panel TCP 9090".to_string()));
    }
}
