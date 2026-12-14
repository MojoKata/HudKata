// swift-tools-version:5.10
// The macOS proof of concept (DEVELOP.md): a throwaway, built and run on GitHub's Apple silicon
// runners by .github/workflows/poc.yml.
import PackageDescription

let package = Package(
    name: "HudKata",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(name: "HudKata", path: "Sources/HudKata"),
    ]
)
