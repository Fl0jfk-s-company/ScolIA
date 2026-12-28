import XCTest
@testable import ScolIACore

/// Miroir de `DisciplineElevePunitionsTest.kt` : l'élève lit ses punitions seulement si l'établissement l'a coché.
final class DisciplineElevePunitionsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testReglageCocheLEleveLitSesPunitions() async throws {
        let s = FauxServeur([
            "GET /eleves/e1/discipline/punitions-famille": (200, #"[{"id":"p1","numero":"P-1","type_libelle":"Devoir supplémentaire","nature":"devoir_supplementaire","motif":"Bavardages répétés en cours.","travail":"Fiche d'exercices.","echeance":null,"donnee_le":"2026-12-10T09:00:00Z","etat":"donnee","etat_libelle":"Donnée","retenue_debut":null,"retenue_fin":null,"retenue_lieu":null,"contestable":false,"contestation_en_cours":false,"contestation_issue":null,"contestation_reponse":null}]"#),
        ])
        let l = try await client(s).mesPunitions("e1")
        XCTAssertEqual(l?.count, 1)
        XCTAssertEqual(l?[0].motif, "Bavardages répétés en cours.")
        XCTAssertEqual(l?[0].contestable, false)
    }

    func testReglageEteintLeServeurRefuseEtLaSectionDisparait() async throws {
        let s = FauxServeur(["GET /eleves/e1/discipline/punitions-famille": (403, "interdit")])
        let l = try await client(s).mesPunitions("e1")
        XCTAssertNil(l)
    }

    func testLeTexteDePerimetreNePromettRienSansLeReglage() {
        XCTAssertTrue(MaDiscipline.perimetre.contains("Si votre établissement l'a autorisé"))
    }
}
