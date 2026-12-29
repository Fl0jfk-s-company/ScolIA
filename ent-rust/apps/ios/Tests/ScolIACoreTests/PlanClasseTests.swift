import XCTest
@testable import ScolIACore

/// Plan de classe (N5) : miroir de `PlanClasseTest.kt`.
final class PlanClasseTests: XCTestCase {
    func testLectureEchangeEtEnregistrement() async throws {
        let plan = #"""
        {"cours_id":"c1","libelle":"Maths","cible":"6A","rangees":2,"colonnes":3,"version":4,
         "places":[{"rang":1,"colonne":1,"eleve_id":"a"},{"rang":1,"colonne":2,"eleve_id":"b"}],
         "eleves":[{"id":"a","nom":"Martin","prenom":"Léa"},{"id":"b","nom":"Noël","prenom":"Sam"},{"id":"c","nom":"Petit","prenom":"Lou"}],
         "modifiable":true}
        """#
        let s = FauxServeur([
            "GET /cahier/plan-classe/cours/c1": (200, plan),
            "PUT /cahier/plan-classe/cours/c1": (200, plan),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let p = try await c.planClasse("c1")
        XCTAssertEqual(PlanClasseRegles.nom(p, "a"), "Léa Martin")
        XCTAssertEqual(PlanClasseRegles.sansPlace(p).map(\.id), ["c"])

        let echange = PlanClasseRegles.deplacer(p, "a", 1, 2)
        XCTAssertEqual(PlanClasseRegles.occupant(echange, 1, 2), "a")
        XCTAssertEqual(PlanClasseRegles.occupant(echange, 1, 1), "b")
        let remplace = PlanClasseRegles.deplacer(echange, "c", 1, 1)
        XCTAssertEqual(PlanClasseRegles.sansPlace(remplace).map(\.id), ["b"])
        XCTAssertNil(PlanClasseRegles.occupant(remplace, 2, 1))

        _ = try await c.enregistrerPlanClasse("c1", PlanClasseRegles.corps(echange), cle: "k")
        let envoye = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(envoye.contains(#""version":4"#) && envoye.contains(#""eleve_id":"a""#), envoye)
    }
}
