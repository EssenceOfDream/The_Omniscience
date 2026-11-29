use std::sync::atomic::AtomicU64;

pub(super) static PROGRAM_WINDOW_ID: AtomicU64 = AtomicU64::new(1);
