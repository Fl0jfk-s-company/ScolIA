import XCTest
@testable import ScolIACore

/// Prévention (migration 7010), miroir de `PreventionTest.kt` et `ContratPreventionTest.kt`.
final class PreventionTests: XCTestCase {
    private func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulesParProfil() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.maPrevention))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.passationsPrevention))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.passationsPrevention))
    }

    func testComptesDUneSeance() {
        XCTAssertEqual(Prevention.faite("20", " 3 ", "1"), EtatSeancePreventionBody(etat: "faite", recueillis: 20, nominatifs: 3, preoccupants: 1))
        XCTAssertNil(Prevention.faite("2", "3", "0"))
        XCTAssertNil(Prevention.faite("", "0", "0"))
    }

    func testContrat() async throws {
        try await ContratModule.verifier("prevention", cas: [
            "famille": { _ = try await $0.preventionFamille() },
            "opposition": { try await $0.preventionOpposer(campagne: "c1", eleve: "e1", opposer: true) },
            "retrait": { try await $0.preventionOpposer(campagne: "c1", eleve: "e1", opposer: false) },
            "campagnes": { _ = try await $0.preventionCampagnes() },
            "campagne": { _ = try await $0.preventionCampagne("c1") },
            "seance_etat": { try await $0.preventionNoterSeance("s1", EtatSeancePreventionBody(etat: "faite", recueillis: 20, nominatifs: 1, preoccupants: 0)) },
        ])
    }
}
