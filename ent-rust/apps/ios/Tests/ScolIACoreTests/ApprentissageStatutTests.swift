import XCTest
@testable import ScolIACore

/// Statut d'apprenant daté (socle 51, lot PBA1) : miroir de `ApprentissageTest.kt`.
final class ApprentissageStatutTests: XCTestCase {
    func testLibellesDeStatut() {
        XCTAssertEqual(Apprentissage.libelleStatut("scolaire"), "Élève")
        XCTAssertEqual(Apprentissage.libelleStatut("apprenti"), "Apprenti")
        XCTAssertEqual(Apprentissage.libelleStatut("apprenti_sans_contrat"), "Apprenti sans contrat")
        XCTAssertEqual(Apprentissage.libelleStatut("inconnu"), "Autre")
    }

    func testLibellesDePeriode() {
        XCTAssertEqual(Apprentissage.libellePeriode(du: "2026-09-01", au: "2026-11-02"), "du 2026-09-01 au 2026-11-02 (exclu)")
        XCTAssertEqual(Apprentissage.libellePeriode(du: "2026-11-02", au: nil), "depuis le 2026-11-02")
    }

    func testDecodageDuStatutDeLApprenti() throws {
        let json = #"[{"id":"a1","eleve_id":"e1","statut":"scolaire","du":"2026-09-01","au":"2026-11-02","source":"inscription","source_ref":null},{"id":"a2","eleve_id":"e1","statut":"apprenti","du":"2026-11-02","au":null,"source":"contrat","source_ref":null}]"#
        let d = JSONDecoder()
        d.keyDecodingStrategy = .useDefaultKeys
        let l = try d.decode([PeriodeStatutMobile].self, from: Data(json.utf8))
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(l[1].au, nil)
        XCTAssertEqual(CheminsApprentissage.monStatut, "/postbac/mon-statut")
    }
}
