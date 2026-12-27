// swift-tools-version:5.9
// ScolIA — appli iOS unique (D-003). Le cœur (`ScolIACore`) est en Foundation pur :
// il compile et se teste aussi sous Linux (`swift test`). L'interface (`ScolIAUI`,
// SwiftUI + AuthenticationServices + LocalAuthentication) ne compile que pour iOS.
// L'appli elle-même (`App/`) est générée par XcodeGen depuis `project.yml`.
import Foundation
import PackageDescription

// Captures d'écran SwiftUI (CI `mobile-ios-captures`, simulateur iOS) : cible de test ajoutée seulement si
// SCOLIA_CAPTURES est défini. Sans elle, `swift test` (Linux) et le build normal restent strictement inchangés.
let cibleCaptures: [Target] = ProcessInfo.processInfo.environment["SCOLIA_CAPTURES"] != nil
    ? [.testTarget(name: "ScolIAUITests", dependencies: ["ScolIAUI", "ScolIACore"])]
    : []

let package = Package(
    name: "ScolIA",
    defaultLocalization: "fr",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "ScolIACore", targets: ["ScolIACore"]),
        .library(name: "ScolIAUI", targets: ["ScolIAUI"]),
    ],
    targets: [
        .target(name: "ScolIACore"),
        // Polices « Académie » (OFL, licences à côté des fichiers), enregistrées au lancement par `Academie`.
        .target(name: "ScolIAUI", dependencies: ["ScolIACore"], resources: [.process("Polices")]),
        .testTarget(name: "ScolIACoreTests", dependencies: ["ScolIACore"]),
    ] + cibleCaptures
)
