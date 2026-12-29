# Duster

Like the `du` CLI but my version to help with cleaning out cruft automatically.

Key Features:

- Find what is taking up the most disk space.
- This includes folders of lots of small files.
- Start from a target directory and focus on only the subtrees.
- Filtering to include / exclude / focus-on gitignores for each subtree to find large gitignores.
- YAML pre-configurable filters for all CLI flag filter combinations to allow presaved presets

Design Principles:

- MacOS only (for now)
- Precompiled binary (Rust)
- Minimal to no 3rd party libraries
- MIT License, Free Open Source Software
- Binary Releases via Github Releases
- CLI Auto checks for updates via `duster update`
- Self-diagnose issues via `duster doctor` subcommand