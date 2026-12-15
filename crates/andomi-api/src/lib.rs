//! Shared contract types between the core, the worker and the frontend.
//!
//! BE-01 only reserves the crate and the protocol identifiers. The full type set
//! (§5.2), naming rules (§5.6) and page range parser are BE-02.

/// Frontend <-> core API identifier (architecture.md §5.1).
pub const JOB_API: &str = "andomi.job/1";

/// Core <-> worker NDJSON protocol identifier (architecture.md §5.5).
pub const WORKER_PROTOCOL: &str = "andomi.worker/1";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_ids_are_versioned() {
        assert!(JOB_API.ends_with("/1"));
        assert!(WORKER_PROTOCOL.ends_with("/1"));
    }
}
