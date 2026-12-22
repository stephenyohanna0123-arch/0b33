# Scripts

This directory contains development, benchmarking, and maintenance scripts for the project. None of these scripts are required to build or run the application; they are convenience tooling for contributors and maintainers.

## Script Reference

| Script | Purpose | Inputs | Outputs | When to run |
| --- | --- | --- | --- | --- |
| `bench_compare.py` | Compares benchmark results between two runs and reports regressions/improvements. | Two benchmark result files (e.g. JSON output from `cargo bench` or a saved baseline). | Human-readable comparison table printed to stdout; non-zero exit code on regression (if configured). | After making performance-sensitive changes, or in CI to detect benchmark regressions. |
| `bench_extract.py` | Extracts and normalizes benchmark measurements from raw benchmark output into a comparable format. | Raw benchmark output file(s). | Normalized benchmark data file (JSON) suitable for `bench_compare.py`. | Before running `bench_compare.py`, or when archiving benchmark baselines. |
| `check-license-policy.py` | Verifies that dependency licenses comply with the project's license policy. | `Cargo.lock` / dependency metadata and the license policy configuration in the repository. | Report of policy violations printed to stdout; non-zero exit code on violations. | In CI and before releases, or after adding/updating dependencies. |
| `check_admin_authorization_matrix.py` | Validates that admin authorization rules match the expected permission matrix. | Source files defining admin routes/handlers and the expected authorization matrix. | List of mismatches printed to stdout; non-zero exit code on mismatch. | In CI and after changing admin routes or authorization logic. |
| `deploy_local.sh` | Deploys the application to a local environment for development/testing. | Local environment configuration (env vars, local config files) and a built binary/container image. | Running local deployment (services started, logs to stdout). | When you need a full local deployment rather than running the binary directly. |
| `generate_error_table.py` | Generates the error code reference table from error definitions in the source code. | Error definition source files (e.g. Rust error enums/constants). | Markdown error table written to the docs (or stdout, depending on flags). | After adding, removing, or renaming error codes; before publishing docs. |
| `indexer.py` | Indexes repository content (e.g. docs or source metadata) into a searchable index. | Repository files and indexer configuration. | Index files written to the configured output directory. | When refreshing the search index locally or as part of a docs build. |
| `install_git_hooks.sh` | Installs the repository's git hooks (e.g. pre-commit checks) into `.git/hooks`. | The hook scripts in the repository and a local git checkout. | Installed hooks in `.git/hooks`; status messages to stdout. | Once after cloning the repository, or after hook scripts are updated. |
| `test_generate_error_table.py` | Unit tests for `generate_error_table.py`. | Test fixtures and the `generate_error_table.py` module. | Test results printed to stdout; non-zero exit code on failure. | After modifying `generate_error_table.py`, and in CI. |

> **Note:** `run_test.sh` is **not** the canonical test runner. Use `cargo test` (or `cargo nextest run` if you have `cargo-nextest` installed) to run the test suite. `run_test.sh` is retained only for legacy convenience and should not be relied upon in CI or documentation.

## Usage Examples

Run the license policy check:

```bash
python3 scripts/check-license-policy.py
```

Validate the admin authorization matrix:

```bash
python3 scripts/check_admin_authorization_matrix.py
```

Extract and compare benchmarks:

```bash
python3 scripts/bench_extract.py --input bench_raw.txt --output bench_current.json
python3 scripts/bench_compare.py bench_baseline.json bench_current.json
```

Regenerate the error table and run its tests:

```bash
python3 scripts/generate_error_table.py
python3 scripts/test_generate_error_table.py
```

Install git hooks after cloning:

```bash
./scripts/install_git_hooks.sh
```

Deploy locally:

```bash
./scripts/deploy_local.sh
```

Refresh the search index:

```bash
python3 scripts/indexer.py
```

## Canonical Test Runner

For running the project's tests, always use:

```bash
cargo test
```

See `CONTRIBUTING.md` for the full development workflow.