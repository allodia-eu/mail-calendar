//! What this process holds in memory, where the system tells a process its own.

use serde::Serialize;

/// Resident memory in KiB. Every field is `None` outside Linux and Android, where the runner asks
/// the system what it can: a parent cannot do that on Linux, where a child's peak starts at its
/// parent's.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Memory {
    /// The most the process ever held, the mapped pages of its program and database included.
    #[serde(rename = "peak_kib")]
    pub(crate) peak: Option<u64>,
    /// What it holds now that is no file's: the heap and the stacks.
    #[serde(rename = "anonymous_kib")]
    pub(crate) anonymous: Option<u64>,
    /// The mapped pages of files it holds now.
    #[serde(rename = "file_kib")]
    pub(crate) file: Option<u64>,
}

impl Memory {
    pub(crate) fn now() -> Self {
        std::fs::read_to_string("/proc/self/status").map_or_default(|status| Self::read(&status))
    }

    fn read(status: &str) -> Self {
        let field = |name: &str| {
            let line = status.lines().find_map(|line| line.strip_prefix(name))?;
            line.trim().strip_suffix("kB")?.trim().parse().ok()
        };
        Self {
            peak: field("VmHWM:"),
            anonymous: field("RssAnon:"),
            file: field("RssFile:"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Memory;

    #[test]
    fn each_figure_is_read_from_its_own_line() {
        let memory = Memory::read(
            "VmHWM:\t   300 kB\nVmRSS:\t 250 kB\nRssAnon:\t 200 kB\nRssFile:\t  50 kB\n",
        );
        assert_eq!(
            (memory.peak, memory.anonymous, memory.file),
            (Some(300), Some(200), Some(50))
        );
    }
}
