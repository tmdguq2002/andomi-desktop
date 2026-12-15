//! Processor registry. Processors (pdf-merge, pdf-split, bg-remove, ...) arrive in
//! BE-13 and later; BE-01 only fixes the crate boundary.

/// Helper ids implemented by this build. Empty until the first processor lands.
pub fn registered_helper_ids() -> &'static [&'static str] {
    &[]
}

/// Protocol the processors are written against.
pub fn protocol() -> &'static str {
    andomi_api::WORKER_PROTOCOL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_has_no_processors_yet() {
        assert!(registered_helper_ids().is_empty());
        assert_eq!(protocol(), "andomi.worker/1");
    }
}
