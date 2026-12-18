import XCTest
@testable import ScolIACore

/// Dossier d'assiduité vu par la famille (socle 12, AS9b) : miroir de `DossierAssiduiteTest.kt`.
final class DossierAssiduiteTests: XCTestCase {
    func me(_ role: String, eleveId: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleveId, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(DossierAssiduiteModule.dossierAssiduite))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleveId: "x1"), droits: []).contient(DossierAssiduiteModule.dossierAssiduite))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(DossierAssiduiteModule.dossierAssiduite))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testLectureDeLaReponseEtChronologie() throws {
        let json = """
        {"eleve_id":"e1","eleve_prenom":"Léa","eleve_nom":"Martin","annee_scolaire":"2026-2027","evenements":[
          {"type":"entretien","type_libelle":"Entretien","libelle":"Rencontre avec la CPE","echeance":null,"jour":"2026-10-05"},
          {"type":"engagement","type_libelle":"Engagement","libelle":"Arriver à l'heure","echeance":"2026-10-20","jour":"2026-10-12"}]}
        """.data(using: .utf8)!
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let dossier = try d.decode(DossierAssiduiteFamille.self, from: json)
        XCTAssertEqual(DossierAssiduite.titre(dossier), "Léa · année 2026-2027")
        let l = DossierAssiduite.chronologie(dossier)
        XCTAssertEqual(l.first?.typeLibelle, "Engagement")
        XCTAssertEqual(DossierAssiduite.ligne(l[0]), "12/10/2026 · Engagement : Arriver à l'heure (échéance 20/10/2026)")
        XCTAssertEqual(DossierAssiduite.ligne(l[1]), "05/10/2026 · Entretien : Rencontre avec la CPE")
        XCTAssertEqual(DossierAssiduite.date("pas une date"), "pas une date")
    }
}
