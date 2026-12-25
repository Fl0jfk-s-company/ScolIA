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

    func testPriseDeConnaissanceDemandeeFaiteOuARefaire() async throws {
        let l = #"""
        [{"id":"p","nature":"note_service","importance":"normale","titre":"Règlement","corps":"Texte","publiee_le":"2026-03-05T08:00:00Z","lue":true,"prise_requise":true,"prise_faite":false,"prise_echeance":"2026-03-20"},
         {"id":"q","nature":"annonce","importance":"normale","titre":"Sortie","corps":"Texte","publiee_le":"2026-03-04T08:00:00Z","lue":true,"prise_requise":true,"prise_faite":true,"prise_echeance":null},
         {"id":"r","nature":"annonce","importance":"normale","titre":"Menu","corps":"Texte","publiee_le":"2026-03-03T08:00:00Z","lue":true}]
        """#
        let s = FauxServeur([
            "GET /publications/fil": (200, l),
            "POST /publications/p/prise-de-connaissance": (200, #"{"publication_id":"p","version":1,"pris_le":"2026-03-06T09:00:00Z"}"#),
        ])
        let c = client(s)
        let fil = Annonces.ordonner(try await c.filAnnonces())
        XCTAssertEqual(fil.map { Annonces.priseAFaire($0) }, [true, false, false])
        XCTAssertEqual(Annonces.nonPrises(fil), 1)
        XCTAssertEqual(Annonces.libellePrise(fil[0]), "Prise de connaissance à faire avant le 20/03/2026")
        XCTAssertEqual(Annonces.libellePrise(fil[1]), "Prise de connaissance faite")
        XCTAssertNil(Annonces.libellePrise(fil[2]))
        XCTAssertTrue(Annonces.detail(fil[0]).hasSuffix("à accuser"))
        XCTAssertEqual(Annonces.priseDeConnaissance("p"), "/publications/p/prise-de-connaissance")
        let r = try await c.prendreConnaissance("p")
        XCTAssertEqual(r.version, 1)
    }
}
