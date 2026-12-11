# The gate of a commit and of a push, which `.githooks/pre-push` runs.
.PHONY: check

check:
	typos
	cargo fmt --all -- --check
	cargo clippy --all-targets -- -D warnings
	cargo test --no-fail-fast
