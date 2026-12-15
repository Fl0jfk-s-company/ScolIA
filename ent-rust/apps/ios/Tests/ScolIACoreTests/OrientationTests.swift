import XCTest
@testable import ScolIACore

/// Orientation (socle 37, lecture seule) : miroir de `OrientationTest.kt`.
final class OrientationTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testVisibleDeLEleveEtDeLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "e1"), droits: []).contient(.orientation))
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.orientation))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.orientation))
    }

    func testDecodageEtSuitesCachees() throws {
        let json = """
        [{"id":"1","eleve_id":"e","motif":"Projet","etat":"tenu","suites_convenues":"À voir","suites_publiees":false,"points_abordes":null,"version":2}]
        """
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let l = try d.decode([EntretienOrientation].self, from: Data(json.utf8))
        XCTAssertEqual(Orientation.libelleEntretien(l[0].etat), "Tenu")
        XCTAssertNil(Orientation.suitesVisibles(l[0]))
        XCTAssertEqual(Orientation.libelleRencontre("proposee"), "Proposée : à confirmer")
        XCTAssertEqual(CheminsOrientation.rencontres("e 1"), "/orientation/eleves/e%201/rencontres")
    }
}
