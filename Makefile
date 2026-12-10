# Factmere. Needs cargo (Rust 1.75+); the explorer needs Node 22 with tsc.

CARGO ?= cargo
FM = target/release/fm
PROFILE ?= smoke

.PHONY: all build test web fixtures consistency bench bars serve clean

all: build web

build:
	$(CARGO) build --release

test:
	$(CARGO) test --release

web:
	npx tsc -p web/tsconfig.json

fixtures: build
	-$(FM) fixtures --json results/fixtures.json
	$(FM) fixtures --evaluator reference --json results/fixtures-reference.json

consistency: build
	-$(FM) consistency --profile $(PROFILE) --json results/consistency-$(PROFILE).json

bench: build
	-$(FM) bench --profile $(PROFILE) --json results/bench-$(PROFILE).json

# Every bar in one go. Use PROFILE=full on the target machine for an
# eligible run.
bars: fixtures consistency bench

serve: build web
	$(FM) serve

clean:
	$(CARGO) clean
	rm -rf results web/dist
