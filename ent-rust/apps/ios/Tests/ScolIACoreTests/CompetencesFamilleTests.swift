import XCTest
@testable import ScolIACore

/// Compétences de l'enfant (socle 22, lecture seule), miroir de `CompetencesFamilleTest.kt`.
final class CompetencesFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let json = """
    [{"id":"p1","eleve_id":"e1","element_id":"x1","element_code":"D1","element_libelle":"Lire et comprendre","composante":"Langages","date":"2026-11-20","statut":"positionne","niveau_code":"M3","niveau_libelle":"Maîtrise satisfaisante","echelle_code":"maitrise","source":"prof","version":1,"publie":true,"annule_le":null,"element_retire":false},
     {"id":"p2","eleve_id":"e1","element_id":"x2","element_code":"D2","element_libelle":"Calculer","composante":null,"date":"2026-12-02","statut":"absent","niveau_code":null,"niveau_libelle":null,"source":"prof","version":1,"publie":true,"element_retire":false},
     {"id":"p3","eleve_id":"e1","element_id":"x3","element_code":"D3","element_libelle":"Annulé","date":"2026-12-03","statut":"positionne","niveau_code":"M1","annule_le":"2026-12-04T08:00:00Z"}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.competences))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.competences))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.competences))
    }

    func testLectureOrdreEtLibelles() async throws {
        let s = FauxServeur(["GET /competences/eleves/e1/positionnements": (200, json)])
        let l = CompetencesFamille.ordonner(try await client(s).positionnementsEleve("e1"))
        XCTAssertEqual(l.map(\.id), ["p2", "p1"])
        XCTAssertEqual(CompetencesFamille.resultat(l[0]), "Absent")
        XCTAssertEqual(CompetencesFamille.resultat(l[1]), "Maîtrise satisfaisante")
        XCTAssertEqual(CompetencesFamille.detail(l[1]), "Langages · 20/11/2026")
        XCTAssertEqual(CompetencesFamille.detail(l[0]), "02/12/2026")
    }

    func testFixturesDuBilanDeCycleDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("bilans_cycle", cas: [
            "liste": {
                let l = try await $0.bilansCycle("e1")
                let b = try XCTUnwrap(l.first)
                XCTAssertEqual(b.prisConnaissance, false)
                XCTAssertEqual(BilansCycle.libelleNiveau(b.composantes[0].niveau), "Maîtrise satisfaisante")
            },
            "connaissance": { try await $0.bilanPrendreConnaissance("e1", bilan: "b1") },
        ])
    }
}
