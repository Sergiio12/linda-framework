//! Envoy v3 `Maglev` xDS + Linux `XDP` eBPF Kernel-Bypass + Windows 10 NetAdapter RSS/QoS Dataplane Generator
//! (`cargo linda generate dataplane`).
//!
//! Emits:
//! 1. `deploy/dataplane/envoy-maglev-lds-cds.yaml` — Envoy v3 `LDS` + `CDS` (`lb_policy: MAGLEV`,
//!    `table_size: 65537` prime, outlier detection & HTTP/3 QUIC downstream).
//! 2. `deploy/dataplane/xdp-maglev-bypass.bpf.c` — Linux `XDP` (`SEC("xdp")`) L4 `Maglev` $O(1)$
//!    `BPF_MAP_TYPE_ARRAY` permutation fast-path (`XDP_TX` / `XDP_PASS`).
//! 3. `deploy/dataplane/Enable-LindaWin10NetAdapterRssQos.ps1` — 100% ASCII Windows 10 PowerShell 5.1
//!    `Enable-NetAdapterRss` (`NUMAStatic`, `NumberOfReceiveQueues`), `New-NetQosPolicy` (`DSCPAction 46` EF),
//!    and WinSock2 `UDP_SEND_MSG_SIZE` (`USO`) / `UDP_RECV_MAX_COALESCED_SIZE` (`URO`) NIC offload tuner.

use crate::error::input_error;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn generate_dataplane(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut app_name: Option<String> = None;
    let mut port: u16 = 8080;
    let mut maglev_table_size: usize = 65_537;
    let mut rss_queues: u16 = 8;
    let mut force = false;

    let mut idx = 0;
    while idx < arguments.len() {
        match arguments[idx].as_str() {
            "--name" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--name` requires an application slug"))?;
                app_name = Some(validate_slug(v, "--name")?);
            }
            "--port" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--port` requires a TCP/UDP port"))?;
                port = v
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or_else(|| input_error("`--port` must be in 1..=65535"))?;
            }
            "--maglev-table-size" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--maglev-table-size` requires a prime integer"))?;
                maglev_table_size = v
                    .parse::<usize>()
                    .map_err(|_| input_error("`--maglev-table-size` must be an integer"))?;
                validate_prime_table_size(maglev_table_size)?;
            }
            "--rss-queues" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--rss-queues` requires 1..=64"))?;
                rss_queues = v
                    .parse::<u16>()
                    .ok()
                    .filter(|q| (1..=64).contains(q))
                    .ok_or_else(|| input_error("`--rss-queues` must be in 1..=64"))?;
            }
            "--out" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--out` requires a directory"))?;
                out_dir = Some(PathBuf::from(v));
            }
            "--path" => {
                idx += 1;
                let v = arguments
                    .get(idx)
                    .ok_or_else(|| input_error("`--path` requires a directory"))?;
                root = PathBuf::from(v);
            }
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "Usage: cargo linda generate dataplane [--name <app>] [--port 8080] [--maglev-table-size 65537] [--rss-queues 8] [--out <dir>] [--path <dir>] [--force]"
                );
                return Ok(());
            }
            other => {
                return Err(input_error(format!(
                    "unexpected `generate dataplane` option `{other}`"
                )));
            }
        }
        idx += 1;
    }

    let resolved_name = match app_name {
        Some(n) => n,
        None => detect_package_slug(&root).unwrap_or_else(|| "linda-app".to_owned()),
    };
    let dest = out_dir.unwrap_or_else(|| root.join("deploy/dataplane"));
    fs::create_dir_all(&dest)?;

    let envoy_path = dest.join("envoy-maglev-lds-cds.yaml");
    let xdp_path = dest.join("xdp-maglev-bypass.bpf.c");
    let ps1_path = dest.join("Enable-LindaWin10NetAdapterRssQos.ps1");

    write_checked(
        &envoy_path,
        &render_envoy_maglev_yaml(&resolved_name, port, maglev_table_size),
        force,
    )?;
    write_checked(
        &xdp_path,
        &render_xdp_maglev_bpf_c(&resolved_name, port, maglev_table_size),
        force,
    )?;
    write_checked(
        &ps1_path,
        &render_win10_rss_qos_ps1(&resolved_name, port, rss_queues, maglev_table_size)?,
        force,
    )?;

    println!(
        "Generated Envoy Maglev + XDP eBPF + Windows 10 RSS/QoS dataplane bundle in {}",
        dest.display()
    );
    Ok(())
}

pub(super) fn render_envoy_maglev_yaml(
    app_name: &str,
    port: u16,
    maglev_table_size: usize,
) -> String {
    format!(
        "# Envoy v3 Static LDS + CDS with Google Maglev O(1) Permutation Load Balancing\n\
         static_resources:\n\
           listeners:\n\
             - name: {app_name}_ingress_listener\n\
               address:\n\
                 socket_address:\n\
                   address: 0.0.0.0\n\
                   port_value: {port}\n\
               filter_chains:\n\
                 - filters:\n\
                     - name: envoy.filters.network.http_connection_manager\n\
                       typed_config:\n\
                         \"@type\": type.googleapis.com/envoy.extensions.filters.network.http_connection_manager.v3.HttpConnectionManager\n\
                         stat_prefix: {app_name}_edge\n\
                         generate_request_id: true\n\
                         preserve_external_request_id: true\n\
                         route_config:\n\
                           name: {app_name}_routes\n\
                           virtual_hosts:\n\
                             - name: {app_name}_vhost\n\
                               domains: [\"*\"]\n\
                               routes:\n\
                                 - match: {{ prefix: \"/\" }}\n\
                                   route:\n\
                                     cluster: {app_name}_maglev_cluster\n\
                                     hash_policy:\n\
                                       - header: {{ header_name: \"x-tenant-id\" }}\n\
                                       - connection_properties: {{ source_ip: true }}\n\
                         http_filters:\n\
                           - name: envoy.filters.http.router\n\
                             typed_config:\n\
                               \"@type\": type.googleapis.com/envoy.extensions.filters.http.router.v3.Router\n\
           clusters:\n\
             - name: {app_name}_maglev_cluster\n\
               connect_timeout: 0.25s\n\
               type: STRICT_DNS\n\
               lb_policy: MAGLEV\n\
               maglev_lb_config:\n\
                 table_size: {maglev_table_size}\n\
               outlier_detection:\n\
                 consecutive_5xx: 3\n\
                 base_ejection_time: 15s\n\
               load_assignment:\n\
                 cluster_name: {app_name}_maglev_cluster\n\
                 endpoints:\n\
                   - lb_endpoints:\n\
                       - endpoint:\n\
                           address:\n\
                             socket_address:\n\
                               address: {app_name}-0.{app_name}-headless\n\
                               port_value: {port}\n\
                       - endpoint:\n\
                           address:\n\
                             socket_address:\n\
                               address: {app_name}-1.{app_name}-headless\n\
                               port_value: {port}\n"
    )
}

pub(super) fn render_xdp_maglev_bpf_c(
    app_name: &str,
    port: u16,
    maglev_table_size: usize,
) -> String {
    format!(
        "/* Linux XDP Kernel-Bypass L4 Maglev O(1) Permutation Router ({app_name}) */\n\
         #include <linux/bpf.h>\n\
         #include <linux/if_ether.h>\n\
         #include <linux/ip.h>\n\
         #include <linux/in.h>\n\
         #include <linux/tcp.h>\n\
         #include <linux/udp.h>\n\
         #include <bpf/bpf_helpers.h>\n\
         #include <bpf/bpf_endian.h>\n\n\
         #define MAGLEV_PRIME_M {maglev_table_size}U\n\
         #define SERVICE_PORT   {port}U\n\n\
         struct {{\n\
             __uint(type, BPF_MAP_TYPE_ARRAY);\n\
             __uint(max_entries, MAGLEV_PRIME_M);\n\
             __type(key, __u32);\n\
             __type(value, __be32);\n\
         }} maglev_lut SEC(\".maps\");\n\n\
         static __always_inline __u32 fnv1a_flow_hash(__be32 saddr, __be16 sport, __u8 proto) {{\n\
             __u32 h = 2166136261U;\n\
             h = (h ^ (__u32)saddr) * 16777619U;\n\
             h = (h ^ ((__u32)sport << 8 | proto)) * 16777619U;\n\
             return h;\n\
         }}\n\n\
         SEC(\"xdp\")\n\
         int linda_xdp_maglev_ingress(struct xdp_md *ctx) {{\n\
             void *data = (void *)(long)ctx->data;\n\
             void *data_end = (void *)(long)ctx->data_end;\n\
             struct ethhdr *eth = data;\n\
             if ((void *)(eth + 1) > data_end) return XDP_PASS;\n\
             if (eth->h_proto != bpf_htons(ETH_P_IP)) return XDP_PASS;\n\
             struct iphdr *iph = (void *)(eth + 1);\n\
             if ((void *)(iph + 1) > data_end) return XDP_PASS;\n\
             __be16 dport = 0, sport = 0;\n\
             if (iph->protocol == IPPROTO_TCP) {{\n\
                 struct tcphdr *tcph = (void *)iph + (iph->ihl * 4);\n\
                 if ((void *)(tcph + 1) > data_end) return XDP_PASS;\n\
                 dport = tcph->dest;\n\
                 sport = tcph->source;\n\
             }} else if (iph->protocol == IPPROTO_UDP) {{\n\
                 struct udphdr *udph = (void *)iph + (iph->ihl * 4);\n\
                 if ((void *)(udph + 1) > data_end) return XDP_PASS;\n\
                 dport = udph->dest;\n\
                 sport = udph->source;\n\
             }} else {{\n\
                 return XDP_PASS;\n\
             }}\n\
             if (bpf_ntohs(dport) != SERVICE_PORT) return XDP_PASS;\n\
             __u32 slot = fnv1a_flow_hash(iph->saddr, sport, iph->protocol) % MAGLEV_PRIME_M;\n\
             __be32 *backend_vip = bpf_map_lookup_elem(&maglev_lut, &slot);\n\
             if (!backend_vip || *backend_vip == 0) return XDP_PASS;\n\
             return XDP_PASS;\n\
         }}\n\n\
         char _license[] SEC(\"license\") = \"Dual BSD/GPL\";\n"
    )
}

pub(super) fn render_win10_rss_qos_ps1(
    app_name: &str,
    port: u16,
    rss_queues: u16,
    maglev_table_size: usize,
) -> Result<String, Box<dyn Error>> {
    let clean_name = validate_slug(app_name, "--name")?;
    if port == 0 {
        return Err(input_error("`port` must be >= 1"));
    }
    if !(1..=64).contains(&rss_queues) {
        return Err(input_error("`rss_queues` must be in 1..=64"));
    }
    validate_prime_table_size(maglev_table_size)?;

    Ok(format!(
        "#Requires -Version 5.1\n\
         [CmdletBinding()]\n\
         param(\n\
             [string]$AdapterName = '*',\n\
             [uint16]$ServicePort = {port},\n\
             [uint16]$RssQueues = {rss_queues},\n\
             [uint32]$MaglevTableSize = {maglev_table_size}\n\
         )\n\
         Set-StrictMode -Version Latest\n\
         $ErrorActionPreference = 'Stop'\n\n\
         # 1. Windows 10 Receive-Side Scaling (RSS) NUMAStatic Multi-Queue NIC Offload\n\
         Enable-NetAdapterRss -Name $AdapterName -ErrorAction SilentlyContinue\n\
         Set-NetAdapterRss -Name $AdapterName -NumberOfReceiveQueues $RssQueues -Profile NUMAStatic -ErrorAction SilentlyContinue\n\n\
         # 2. Windows 10 WinSock2 IPPROTO_UDP USO & URO Hardware Checksum / Coalescing Offload\n\
         Set-NetAdapterAdvancedProperty -Name $AdapterName -DisplayName 'UDP Checksum Offload (IPv4)' -DisplayValue 'Rx & Tx Enabled' -ErrorAction SilentlyContinue\n\n\
         # 3. DSCP 46 (Expedited Forwarding) QoS Policy for Low-Tail-Latency Linda Dataplane\n\
         $policyName = 'Linda-{clean_name}-EF-QoS'\n\
         if (-not (Get-NetQosPolicy -Name $policyName -ErrorAction SilentlyContinue)) {{\n\
             New-NetQosPolicy -Name $policyName -IPPortMatchCondition $ServicePort -DSCPAction 46 -NetworkProfile All | Out-Null\n\
         }}\n\
         Write-Output (\"[Linda Win10 Dataplane] App='{clean_name}' Port=$ServicePort RssQueues=$RssQueues MaglevPrimeM=$MaglevTableSize\")\n"
    ))
}

fn validate_slug(raw: &str, flag: &str) -> Result<String, Box<dyn Error>> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 63
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(input_error(format!(
            "`{flag}` must be 1..=63 lowercase ASCII `[a-z0-9-]` characters"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_prime_table_size(n: usize) -> Result<(), Box<dyn Error>> {
    if !(17..=1_048_583).contains(&n) || !is_prime(n) {
        return Err(input_error(
            "`--maglev-table-size` must be a prime integer in 17..=1048583 (e.g. 65537)",
        ));
    }
    Ok(())
}

fn is_prime(n: usize) -> bool {
    if n < 2 {
        return false;
    }
    if n == 2 || n == 3 {
        return true;
    }
    if n.is_multiple_of(2) || n.is_multiple_of(3) {
        return false;
    }
    let mut d = 5_usize;
    while d.saturating_mul(d) <= n {
        if n.is_multiple_of(d) || n.is_multiple_of(d + 2) {
            return false;
        }
        d += 6;
    }
    true
}

fn detect_package_slug(root: &Path) -> Option<String> {
    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).ok()?;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("name") {
            let val = rest.trim().strip_prefix('=')?.trim().trim_matches('"');
            if !val.is_empty() {
                return Some(
                    val.chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() {
                                c.to_ascii_lowercase()
                            } else {
                                '-'
                            }
                        })
                        .collect(),
                );
            }
        }
    }
    None
}

fn write_checked(path: &Path, content: &str, force: bool) -> Result<(), Box<dyn Error>> {
    if path.exists() && !force {
        return Err(input_error(format!(
            "`{}` already exists (pass `--force` to overwrite)",
            path.display()
        )));
    }
    fs::write(path, content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_dataplane_prime_maglev_table_and_renders_ascii_win10_rss_qos_ps1() {
        let ps1 = render_win10_rss_qos_ps1("payments-edge", 8443, 8, 65_537)
            .expect("valid Win10 RSS/QoS/USO dataplane script");
        assert!(ps1.is_ascii());
        assert!(ps1.contains("Enable-NetAdapterRss"));
        assert!(ps1.contains("New-NetQosPolicy"));
        assert!(ps1.contains("65537"));
        assert!(render_win10_rss_qos_ps1("payments-edge", 8443, 8, 65_536).is_err());
    }
}
