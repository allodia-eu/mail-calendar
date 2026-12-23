//! How much the process has allocated, in a build with the `count-allocations` feature.

use serde::Serialize;

#[cfg(feature = "count-allocations")]
#[global_allocator]
static COUNTED: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;

/// Allocations since the process started, or between two such readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Allocations {
    /// Allocations and the reallocations that grew or shrank one.
    pub(crate) count: usize,
    /// Bytes asked for.
    pub(crate) bytes: usize,
}

impl Allocations {
    /// Whether this build counts.
    pub(crate) const COUNTED: bool = cfg!(feature = "count-allocations");

    /// The total so far, on every thread; zero in a build that does not count.
    #[cfg(feature = "count-allocations")]
    pub(crate) fn so_far() -> Self {
        let stats = COUNTED.stats();
        Self {
            count: stats.allocations + stats.reallocations,
            bytes: stats.bytes_allocated,
        }
    }

    /// The total so far, on every thread; zero in a build that does not count.
    #[cfg(not(feature = "count-allocations"))]
    pub(crate) const fn so_far() -> Self {
        Self { count: 0, bytes: 0 }
    }

    /// What was allocated between `earlier` and this reading.
    pub(crate) const fn since(self, earlier: Self) -> Self {
        Self {
            count: self.count - earlier.count,
            bytes: self.bytes - earlier.bytes,
        }
    }
}
