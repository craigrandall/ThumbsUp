# ThumbsUp gate helper. Run from repo root, on committed HEAD
#
# Replaces `cargo fmt --check; cargo check; cargo clippy --all-targets --all-features -- -D warnings; cargo test; cargo build --release`
# as go-forward gate.
#
# Usage:
#   .\gate.ps1

$ErrorActionPreference = "Stop"
$env:RUSTFLAGS = "-D warnings"  # match CI environment
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings  # superset of CI
cargo check --workspace
cargo test --workspace --all-features -- --nocapture
cargo build --release
uv run scripts/check-comment-ratchet.py  # add to gate to avoid CI surprises