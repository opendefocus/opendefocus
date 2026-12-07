# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.1](https://github.com/opendefocus/opendefocus/compare/circle-of-confusion-v0.3.0...circle-of-confusion-v0.3.1) - 2026-12-07

### Other

- *(deps)* bump approx from 0.5.1 to 0.7.0 ([#183](https://github.com/opendefocus/opendefocus/pull/183))

## [0.3.0](https://github.com/opendefocus/opendefocus/compare/circle-of-confusion-v0.2.7...circle-of-confusion-v0.3.0) - 2026-10-23

### Added

- *(circle-of-confusion)* add the circle-of-confusion crate

### Build

- Remove unused dependencies and align test dependencies with the workspace.

## [0.2.7](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.6...v0.2.7) - 2026-01-09

### Other

- protobuf vendored feature

## [0.2.6](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.5...v0.2.6) - 2026-01-09

### Added

- Add protobuf compiler if not found by default

## [0.2.5](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.4...v0.2.5) - 2025-12-06

### Other

- Add documented crate

## [0.2.4](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.3...v0.2.4) - 2025-11-18

### Other

- Add wasmtime as optional dependency (Python only)

## [0.2.3](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.2...v0.2.3) - 2025-11-14

### Other

- Revert naming of data objects to original names

## [0.2.2](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.1...v0.2.2) - 2025-11-14

### Other

- Rename settings to CircleOfConfusionSettings and Calculator to CircleOfConfusionCalculator for unique naming

## [0.2.1](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.2.0...v0.2.1) - 2025-11-12

### Other

- Add `wasm-bindings` feature that conditionally enables the ABI interface.

## [0.2.0](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.1.4...v0.2.0) - 2025-11-11

### Other

- Add support for Wasm runtime

## [0.1.4](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.1.3...v0.1.4) - 2025-10-29

### Other

- Fix for unwinding panics on no-std
- Restructure features to now have `std` enabled by default but optionally disable by not using default features.

## [0.1.3](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.1.2...v0.1.3) - 2025-10-21

### Other

- Add docs to lib

## [0.1.2](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.1.1...v0.1.2) - 2025-10-20

### Other

- Simply calculator inversion logic and fix readme test

## [0.1.1](https://codeberg.org/olivebowl/circle-of-confusion/compare/v0.1.0...v0.1.1) - 2025-10-20

### Other

- Fix tests link and change name for license in readme
- Improve Readme, pypi config and Cargo.toml

## [0.1.0](https://codeberg.org/olivebowl/circle-of-confusion/releases/tag/v0.1.0) - 2025-10-18

### Other

- Initial release
