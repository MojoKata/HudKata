// swift-tools-version:5.10
// The macOS proof of concept (DEVELOP.md): a throwaway, built and run on GitHub's Apple silicon
// runners by .github/workflows/poc.yml.
import PackageDescription

let package = Package(
    name: "HudKata",
    platforms: [.macOS(.v14)],
    targets: [
        // A display made in software, for the round to park windows with two (a private API, used by the
        // round alone).
        .target(name: "CVirtualDisplay", path: "Sources/CVirtualDisplay",
                linkerSettings: [.unsafeFlags(["-Xlinker", "-undefined", "-Xlinker", "dynamic_lookup"])]),
        .executableTarget(name: "HudKata", dependencies: ["CVirtualDisplay"], path: "Sources/HudKata"),
    ]
)
