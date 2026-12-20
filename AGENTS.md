# Agent notes

## Build directory
- Build in the repository's own `target/`. Do not set `CARGO_TARGET_DIR` to `/tmp`, `/dev/shm` or a per-task folder, and do not copy the repo elsewhere to build it. Every extra target dir costs several GB (rhwp alone is over 1 GB per build) and filled the mini PC disk once.
- Put probes and scratch files in one folder you remove when the task ends.
- Local toolchain: `export PATH="$HOME/.local/toolchains/zig-wrappers:$HOME/.cargo/bin:$HOME/.local/share/zigcc/bin:$PATH"` (this server has no `ar`; the zig wrappers stand in).
