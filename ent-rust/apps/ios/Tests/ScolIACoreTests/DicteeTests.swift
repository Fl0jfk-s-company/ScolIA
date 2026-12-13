import XCTest
@testable import ScolIACore

final class DicteeTests: XCTestCase {
    func testLeTexteDicteSAjouteALaSuite() {
        XCTAssertEqual(Dictee.ajouter("", "Bonjour"), "Bonjour")
        XCTAssertEqual(Dictee.ajouter("Bonjour ", " à tous \n"), "Bonjour à tous")
        XCTAssertEqual(Dictee.ajouter("Bonjour", "   "), "Bonjour")
        XCTAssertEqual(Dictee.ajouter("a\n", "b"), "a b")
    }

    func testApercuPartielNeModifiePasLaBase() {
        let base = "Bonjour"
        XCTAssertEqual(Dictee.apercu(base, "la"), "Bonjour la")
        XCTAssertEqual(base, "Bonjour")
    }

    func testLaMentionDitQueLeSonResteSurLAppareil() {
        XCTAssertTrue(Dictee.mention.contains("n'est jamais envoyé"))
    }
}
