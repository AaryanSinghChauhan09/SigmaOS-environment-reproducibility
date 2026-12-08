#![forbid(unsafe_code)]
//! SigmaOS-environment-reproducibility — environment fingerprinting.
//!
//! Builds a deterministic fingerprint of the build/runtime
//! environment: os-release, kernel, key tool versions, CPU arch,
//! and relevant env vars. Used to verify two environments match.

use std::collections::BTreeMap;

/// One fingerprinted fact.
#[derive(Debug, Clone)]
pub struct Fact {
    pub key: String,
    pub value: String,
    pub source: String, // "os-release", "uname", "tool", "env"
}

/// Run command, capture first line of stdout.
fn probe(cmd: &str, args: &[&str]) -> Option<String> {
    std::process::Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(str::to_string)
        })
        .filter(|s| !s.is_empty())
}

/// OS identity facts.
pub fn os_facts() -> Vec<Fact> {
    let mut out = Vec::new();
    if let Ok(t) = std::fs::read_to_string("/etc/os-release") {
        for line in t.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                if matches!(key, "ID" | "VERSION_ID" | "PRETTY_NAME" | "ID_LIKE") {
                    out.push(Fact {
                        key: format!("os.{key}"),
                        value: v.trim().trim_matches('"').to_string(),
                        source: "os-release".into(),
                    });
                }
            }
        }
    }
    out
}

/// Kernel facts.
pub fn kernel_facts() -> Vec<Fact> {
    let mut out = Vec::new();
    if let Some(r) = probe("uname", &["-r"]) {
        out.push(Fact {
            key: "kernel.release".into(),
            value: r,
            source: "uname".into(),
        });
    }
    if let Some(m) = probe("uname", &["-m"]) {
        out.push(Fact {
            key: "kernel.machine".into(),
            value: m,
            source: "uname".into(),
        });
    }
    out
}

/// Toolchain versions: rustc/cargo/gcc/clang/python/node.
pub const TOOLS: &[(&str, &[&str], &str)] = &[
    ("rustc", &["--version"], "rustc"),
    ("cargo", &["--version"], "cargo"),
    ("gcc", &["--version"], "gcc"),
    ("clang", &["--version"], "clang"),
    ("python3", &["--version"], "python"),
    ("node", &["--version"], "node"),
    ("go", &["version"], "go"),
];

/// Probe tool versions.
pub fn tool_facts() -> Vec<Fact> {
    TOOLS
        .iter()
        .filter_map(|(cmd, args, key)| {
            probe(cmd, args).map(|v| Fact {
                key: format!("tool.{key}"),
                value: v,
                source: "tool".into(),
            })
        })
        .collect()
}

/// Environment variables that affect builds.
pub const ENV_VARS: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "TZ",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CC",
    "CXX",
    "CFLAGS",
    "PKG_CONFIG_PATH",
    "LD_LIBRARY_PATH",
];

/// Env var facts (only set ones).
pub fn env_facts() -> Vec<Fact> {
    ENV_VARS
        .iter()
        .filter_map(|k| {
            std::env::var(k).ok().map(|v| Fact {
                key: format!("env.{k}"),
                value: v,
                source: "env".into(),
            })
        })
        .collect()
}

/// Full fingerprint.
pub fn fingerprint() -> Vec<Fact> {
    let mut out = os_facts();
    out.extend(kernel_facts());
    out.extend(tool_facts());
    out.extend(env_facts());
    out
}

/// Render fingerprint as sorted key=value lines.
pub fn render(facts: &[Fact]) -> String {
    let mut out = String::new();
    for f in facts {
        out.push_str(&format!("{} = {}\n", f.key, f.value));
    }
    out
}

/// Parse rendered fingerprint back.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// Compare two fingerprints → differing keys.
pub fn diff(
    a: &BTreeMap<String, String>,
    b: &BTreeMap<String, String>,
) -> Vec<(String, Option<String>, Option<String>)> {
    let mut out = Vec::new();
    for (k, va) in a {
        match b.get(k) {
            Some(vb) if vb != va => out.push((k.clone(), Some(va.clone()), Some(vb.clone()))),
            None => out.push((k.clone(), Some(va.clone()), None)),
            _ => {}
        }
    }
    for (k, vb) in b {
        if !a.contains_key(k) {
            out.push((k.clone(), None, Some(vb.clone())));
        }
    }
    out.sort_by(|x, y| x.0.cmp(&y.0));
    out
}

/// Stable hash of a fingerprint (FNV-1a 64).
pub fn hash(facts: &[Fact]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for f in facts {
        for b in f.key.bytes().chain(f.value.bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_nonempty() {
        let f = fingerprint();
        assert!(!f.is_empty());
        assert!(f.iter().any(|x| x.key.starts_with("os.")));
        assert!(f.iter().any(|x| x.key.starts_with("kernel.")));
    }

    #[test]
    fn render_parse_roundtrip() {
        let f = vec![
            Fact {
                key: "a.b".into(),
                value: "1".into(),
                source: "x".into(),
            },
            Fact {
                key: "c.d".into(),
                value: "two".into(),
                source: "x".into(),
            },
        ];
        let t = render(&f);
        let p = parse(&t);
        assert_eq!(p.get("a.b").unwrap(), "1");
        assert_eq!(p.get("c.d").unwrap(), "two");
    }

    #[test]
    fn diff_facts() {
        let mut a = BTreeMap::new();
        let mut b = BTreeMap::new();
        a.insert("k1".into(), "v1".into());
        a.insert("k2".into(), "same".into());
        b.insert("k1".into(), "v2".into());
        b.insert("k2".into(), "same".into());
        b.insert("k3".into(), "new".into());
        let d = diff(&a, &b);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn hash_stable() {
        let f = vec![Fact {
            key: "a".into(),
            value: "b".into(),
            source: "s".into(),
        }];
        assert_eq!(hash(&f), hash(&f));
    }
}
