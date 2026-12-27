import XCTest
@testable import ScolIACore

final class AnniversairesTests: XCTestCase {
    func testLigneDeLAccueil() {
        XCTAssertNil(Anniversaires.ligne(SemaineAnniversaires(jours: [FetesJour(date: "2026-03-02")])))
        let a = SemaineAnniversaires(jours: [FetesJour(
            date: "2026-03-02",
            eleves: [FeteEleve(prenom: "Harry", nom: "Potter", classe: "3A")],
            personnels: [FetePersonnel(prenom: "Severus", nom: "Rogue")]
        )])
        XCTAssertEqual(Anniversaires.ligne(a), "Anniversaires du jour : Harry Potter (3A), Severus Rogue")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("anniversaires", cas: [
            "anniversaires": { _ = try await $0.anniversairesDuJour() },
        ])
    }
}
