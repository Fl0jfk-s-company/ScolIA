import XCTest
@testable import ScolIACore

/// Avenants côté famille (socle 39, lot ST1) : miroir de `OffresStageTest.kt`.
final class OffresStageTests: XCTestCase {
    func testLesAvenantsSeDemandentPourUnStage() async throws {
        // Sans le stage, la liste est réservée à l'équipe ; l'organisme peut manquer.
        let s = FauxServeur([
            "GET /stages/avenants?stage=s1": (200, #"""
            [{"id":"a1","stage_id":"s1","eleve":"Léa","organisme":null,"origine":"famille","nouveau_du":null,"nouveau_au":"2027-02-12","nouveau_tuteur":null,"motif":"Fermeture","etat":"a_signer","reponse":null,"cree_le":"2027-02-01","signe_le":null}]
            """#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let l = try await c.avenantsStage("s1")
        XCTAssertEqual(l.map { OffresStage.etatAvenant($0.etat) }, ["À signer sur papier"])
    }
}
