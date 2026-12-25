import XCTest
@testable import ScolIACore

final class AccueilVisitesTests: XCTestCase {
    func testEditionDuJourOuProchaineSinonDerniere() {
        func e(_ id: String, _ jour: String, _ statut: String = "ouverte") -> EditionPo {
            EditionPo(id: id, statut: statut, titre: "Portes ouvertes", jour: jour)
        }
        let l = [e("a", "2027-01-10"), e("b", "2027-03-01"), e("c", "2027-02-01", "brouillon")]
        XCTAssertEqual(AccueilVisites.editionCourante(l, aujourdhui: "2027-02-15")?.id, "b")
        XCTAssertEqual(AccueilVisites.editionCourante(l, aujourdhui: "2027-04-01")?.id, "b")
        XCTAssertNil(AccueilVisites.editionCourante([e("x", "2027-01-01", "archivee")], aujourdhui: "2027-01-01"))
    }

    func testPointage() {
        XCTAssertEqual(AccueilVisites.gestePointage(VisiteurPo(id: "1", nom: "Durand", statut: "inscrit")), "venu")
        XCTAssertNil(AccueilVisites.gestePointage(VisiteurPo(id: "1", nom: "Durand", statut: "annule")))
        XCTAssertEqual(AccueilVisites.moment("2027-01-04T09:00:00Z"), "lundi 4 janvier à 10h00")
    }
}
