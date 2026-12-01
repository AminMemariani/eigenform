# Convenience targets. Every target is a thin wrapper around cargo / npm.
.PHONY: help setup dev test lint app dmg cli install clean

help:            ## list targets
	@grep -E '^[a-z-]+:.*##' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  make %-8s %s\n", $$1, $$2}'

setup:           ## install JS dependencies (Rust deps are fetched by cargo)
	NODE_ENV=development npm ci --include=dev --no-audit --no-fund

dev: setup       ## run the desktop app with hot reload
	npm run tauri dev

test:            ## kernel, fixture and frontend tests
	npm run build
	cargo test --workspace
	npm test

lint:            ## clippy + TypeScript type-check
	cargo clippy --workspace --all-targets -- -D warnings
	npm run typecheck

app: setup       ## release build of the desktop app
	npm run tauri build -- --bundles app

dmg: setup       ## macOS disk image
	npm run tauri build -- --bundles app,dmg

cli:             ## headless CLI into ~/.cargo/bin
	cargo install --path crates/eigenform-cli --locked

install:         ## build and install app + CLI for this machine
	./scripts/install.sh

clean:           ## remove build outputs
	cargo clean
	rm -rf dist node_modules
