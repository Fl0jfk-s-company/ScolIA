import XCTest
@testable import ScolIACore

/// Socle 28 : modules fermés, régimes, porte fermée (miroir de `OuvertureTest.kt`).
final class OuvertureTests: XCTestCase {
    private func s(_ t: String) throws -> SessionPortail { try ApiClient.decodeur.decode(SessionPortail.self, from: Data(t.utf8)) }

    func testModuleServeur() {
        XCTAssertEqual(Ouverture.moduleServeur("cdi"), "cdi")
        XCTAssertEqual(Ouverture.moduleServeur("notes"), "evaluations")
        XCTAssertNil(Ouverture.moduleServeur("messagerie"))
    }

    func testBandeauEtLectureSeule() throws {
        let d = try s(#"{"modules":{"regimes":[{"code":"evaluations","regime":"doublon"}]}}"#)
        XCTAssertEqual(Ouverture.bandeau("notes", d), Ouverture.doublon)
        XCTAssertNil(Ouverture.bandeau("messagerie", d))
        XCTAssertEqual(Ouverture.bandeau("messagerie", try s(#"{"modules":{"lecture_seule":true}}"#)), Ouverture.lectureSeule)
        XCTAssertNil(Ouverture.bandeau("notes", nil))
    }

    func testPorteFermee() throws {
        let p = try XCTUnwrap(try s(#"{"porte_fermee":{"message":"Bientôt.","prevue_le":"2027-09-01"}}"#).porteFermee)
        XCTAssertNotNil(Ouverture.datePrevue(p))
        XCTAssertEqual(p.message, "Bientôt.")
    }
}
