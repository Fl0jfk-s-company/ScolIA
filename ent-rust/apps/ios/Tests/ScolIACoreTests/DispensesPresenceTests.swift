import XCTest
@testable import ScolIACore

/// Dispenses de présence vues par la famille (socle 12, AS8) : miroir de `DispensesPresenceTest.kt`.
final class DispensesPresenceTests: XCTestCase {
    func me(_ role: String, eleveId: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleveId, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(DispensesPresenceModule.dispensesPresence))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleveId: "x1"), droits: []).contient(DispensesPresenceModule.dispensesPresence))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(DispensesPresenceModule.dispensesPresence))
    }

    func testLectureDeLaReponseEtTri() throws {
        let json = """
        [{"id":"d1","eleve_id":"e1","eleve_nom":"Léa Martin","portee":"matiere","cible":"EPS","debut":"2026-09-01","fin":"2026-10-01",
          "presence_requise":true,"intitule":null,"origine":"demande","etat":"close","cree_le":"2026-09-01T08:00:00Z"},
         {"id":"d2","eleve_id":"e1","portee":"cours","cible":"EPS · jeudi 08:00–09:00","debut":"2026-12-14","fin":"2027-01-28",
          "presence_requise":false,"intitule":"Piscine du jeudi","origine":"decision","etat":"active"}]
        """.data(using: .utf8)!
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let l = try d.decode([DispensePresenceFamille].self, from: json)
        let t = DispensesPresence.tri(l)
        XCTAssertEqual(t.first?.id, "d2")
        XCTAssertEqual(DispensesPresence.ligne(t[0]), "Piscine du jeudi · EPS · jeudi 08:00–09:00 · du 14/12/2026 au 28/01/2027 : dispensé de venir : l'absence n'est pas comptée (en cours)")
        XCTAssertEqual(DispensesPresence.ligne(t[1]), "EPS · du 01/09/2026 au 01/10/2026 : présent en cours, dispensé de pratique (terminée)")
        XCTAssertEqual(DispensesPresence.date("pas une date"), "pas une date")
    }
}
