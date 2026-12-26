import XCTest
@testable import ScolIACore

/// Cahier de textes (socle 20, C11), miroir de `CahierContratTest.kt`.
final class CahierContratTests: XCTestCase {
    func testLaPlageCouvreQuinzeJoursAvantEtApres() {
        XCTAssertEqual(Chemins.cahierSeances(jour: "2027-03-08"), "/cahier/seances?du=2027-02-22&au=2027-03-22")
        XCTAssertEqual(Chemins.cahierEleve("e1", jour: "2027-03-08"), "/cahier/mon-cahier?du=2027-02-22&au=2027-03-22&eleve_id=e1")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("cahier", cas: [
            "mon_cahier": { _ = try await $0.cahierEleve(eleveId: "e1", jour: "2027-03-08") },
            "seances": { _ = try await $0.cahierSeances(jour: "2027-03-08") },
        ])
    }
}
