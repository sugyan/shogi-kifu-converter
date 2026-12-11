# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.1](https://github.com/sugyan/shogi-kifu-converter/compare/0.3.0...0.3.1) - 2026-12-11

### Added

- read and write 変化 blocks in KI2 ([#41](https://github.com/sugyan/shogi-kifu-converter/pull/41))

## [0.3.0](https://github.com/sugyan/shogi-kifu-converter/compare/0.2.2...0.3.0) - 2026-11-29

### Other

- set up release-plz for automated releases ([#35](https://github.com/sugyan/shogi-kifu-converter/pull/35))
- Read JKF drops and CSA positions correctly, and stop two panics in parse_*_str ([#34](https://github.com/sugyan/shogi-kifu-converter/pull/34))
- Make KIF/KI2 parsing strict and fix the issues filed during #26 ([#33](https://github.com/sugyan/shogi-kifu-converter/pull/33))
- Fix parser and converter bugs for edge cases and handicap presets ([#26](https://github.com/sugyan/shogi-kifu-converter/pull/26))
