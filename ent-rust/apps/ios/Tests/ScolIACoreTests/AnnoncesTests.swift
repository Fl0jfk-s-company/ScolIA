import XCTest
@testable import ScolIACore

/// Informations de l'établissement (socle 17), miroir de `AnnoncesTest.kt`.
final class AnnoncesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let fil = #"""
    [{"id":"b","nature":"annonce","statut":"publiee","version":1,"epinglee":false,"importance":"normale","titre":"Réunion","chapeau":"Résumé","corps":"Détails","publiee_le":"2026-03-05T08:00:00Z","eleve_id":null,"lue":false},
     {"id":"a","nature":"note_service","statut":"publiee","version":2,"epinglee":true,"importance":"importante","titre":"Fermeture","chapeau":null,"corps":"Le site ferme.","publiee_le":"2026-03-01T08:00:00Z","eleve_id":"e1","lue":true},
     {"id":"c","nature":"actualite","statut":"publiee","version":1,"epinglee":false,"importance":"normale","titre":"Sortie","chapeau":null,"corps":"","publiee_le":"2026-03-07T08:00:00Z","eleve_id":null,"lue":true}]
    """#

    func testModulePourTousLesProfils() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.annonces))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.annonces))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: []).contient(.annonces))
    }

    func testFilTriEtLibelles() async throws {
        let s = FauxServeur(["GET /publications/fil": (200, fil)])
        let lu = try await client(s).filAnnonces()
        let l = Annonces.ordonner(lu)
        XCTAssertEqual(l.map(\.id), ["a", "c", "b"])
        XCTAssertEqual(Annonces.resume(l), "1 information non lue")
        XCTAssertEqual(Annonces.detail(l[0]), "épinglée · importante · Note de service · 01/03/2026")
        XCTAssertEqual(Annonces.detail(l[2]), "Annonce · 05/03/2026 · non lue")
        XCTAssertEqual(Annonces.texte(l[2]), "Résumé\n\nDétails")
        XCTAssertEqual(Annonces.resume(l.filter { $0.lue == true }), "Tout est lu.")
        XCTAssertEqual(Annonces.resume([]), "Aucune information pour le moment.")
    }

    func testAccuseDeLecture() async throws {
        XCTAssertEqual(Annonces.lue("b"), "/publications/b/lue")
        let s = FauxServeur(["POST /publications/b/lue": (200, #"{"lue":true}"#)])
        let r = try await client(s).accuserLecture("b")
        XCTAssertEqual(r.lue, true)
    }
}
