# The macOS proof of concept

A throwaway (`DEVELOP.md`, "The macOS proof of concept"): spikes that answer what macOS lets
HudKata do to another app's window. `.github/workflows/poc.yml` builds it and runs it on an Apple
silicon runner; the run's `poc-results` artifact holds `results.json`, the pictures, and a
screenshot and recording of the run.

On a Mac (macOS 14 or newer, Xcode's command line tools), from the repository's top folder:

```sh
swift build -c release --package-path poc
poc/.build/release/HudPoC results
```

Run it from a terminal that has Accessibility and Screen Recording (System Settings › Privacy &
Security), since a tool started from it gets the terminal's permissions.
