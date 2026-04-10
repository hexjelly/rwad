# Default WAD paths (override on the command line: just run-doom1 WAD=path/to/custom.wad)
DOOM1_WAD := "tests/common/fixtures/freedoom1.wad"
DOOM2_WAD := "tests/common/fixtures/freedoom2.wad"

# Show available recipes
default:
    @just --list

# ── Library ──────────────────────────────────────────────────────────────────

# Check the library only (fast, no codegen)
check:
    cargo check --lib

# Build the library (debug)
build-lib:
    cargo build --lib

# Build the library (release)
build-lib-release:
    cargo build --lib --release

# ── wadview binary ──────────────────────────────────────────────────────────

# Build wadview (debug)
build:
    cargo build --bin wadview

# Build wadview (release)
build-release:
    cargo build --release --bin wadview

# Run wadview (debug) with no arguments
run:
    cargo run --bin wadview

# Run wadview (debug) with freedoom1.wad
run-doom1 WAD=DOOM1_WAD:
    cargo run --bin wadview -- "{{WAD}}"

# Run wadview (debug) with freedoom2.wad
run-doom2 WAD=DOOM2_WAD:
    cargo run --bin wadview -- "{{WAD}}"

# Build release and run with freedoom1.wad
release-doom1 WAD=DOOM1_WAD:
    cargo build --release --bin wadview
    ./target/release/wadview "{{WAD}}"

# Build release and run with freedoom2.wad
release-doom2 WAD=DOOM2_WAD:
    cargo build --release --bin wadview
    ./target/release/wadview "{{WAD}}"

# ── Tests ────────────────────────────────────────────────────────────────────

# Run all tests
test:
    cargo test

# Run tests with output visible (useful for debugging)
test-verbose:
    cargo test -- --nocapture

# Run only doom1 integration tests
test-doom1:
    cargo test --test doom1

# Run only doom2 integration tests
test-doom2:
    cargo test --test doom2

# ── Code quality ─────────────────────────────────────────────────────────────

# Run clippy lints
lint:
    cargo clippy --all-targets -- -D warnings

# Format code
fmt:
    cargo fmt

# Format check (CI-safe, no writes)
fmt-check:
    cargo fmt -- --check

# ── Combined workflows ────────────────────────────────────────────────────────

# Full CI check: format, lint, test
ci: fmt-check lint test

# Quick iteration loop: check + test
dev: check test
