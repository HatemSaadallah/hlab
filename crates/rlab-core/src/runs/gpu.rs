//! GPU load from `nvidia-smi`, locally or on a target over SSH.

use std::process::{Command, Stdio};

const QUERY: &str =
    "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw";

#[derive(Debug, Clone, PartialEq)]
pub struct GpuSample {
    pub name: String,
    pub util_percent: f32,
    pub mem_used_mib: f32,
    pub mem_total_mib: f32,
    pub temp_c: f32,
    pub power_w: f32,
}

/// Parse one CSV line of the query above (no header, no units).
pub fn parse(line: &str) -> Option<GpuSample> {
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    let [name, util, used, total, temp, power] = fields.as_slice() else {
        return None;
    };
    let number = |text: &str| text.parse::<f32>().unwrap_or(f32::NAN);
    Some(GpuSample {
        name: (*name).to_string(),
        util_percent: number(util),
        mem_used_mib: number(used),
        mem_total_mib: number(total),
        temp_c: number(temp),
        power_w: number(power),
    })
}

/// One sample per GPU. `host` samples a remote machine over SSH. No GPU, no driver or
/// an unreachable host gives an empty list: the studio shows "no GPU".
pub fn sample(host: Option<&str>) -> Vec<GpuSample> {
    let args = [QUERY, "--format=csv,noheader,nounits"];
    let output = match host {
        Some(host) => Command::new("ssh")
            .args(crate::util::ssh::shared_connection_options())
            .args(["-o", "BatchMode=yes", "--", host, "nvidia-smi"])
            .args(args)
            .stdin(Stdio::null())
            .output(),
        None => Command::new("nvidia-smi")
            .args(args)
            .stdin(Stdio::null())
            .output(),
    };
    let Ok(output) = output else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(parse)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_nvidia_smi_line() {
        let sample =
            parse("NVIDIA GeForce RTX 4060 Laptop GPU, 37, 1520, 8188, 54, 18.42").unwrap();
        assert_eq!(sample.mem_total_mib, 8188.0);
        assert_eq!(sample.util_percent, 37.0);
    }

    #[test]
    fn rejects_lines_with_missing_fields() {
        assert!(parse("GPU, 37").is_none());
    }
}
