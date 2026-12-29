import XCTest
@testable import ScolIACore

final class DicteeTests: XCTestCase {
    func testLaDicteeSAjouteSansDepasser() {
        XCTAssertEqual(Dictee.ajouter("", " Bonjour ", max: 100), "Bonjour")
        XCTAssertEqual(Dictee.ajouter("Bonjour ", "à tous", max: 100), "Bonjour à tous")
        XCTAssertEqual(Dictee.ajouter("abc", "  ", max: 100), "abc")
        XCTAssertEqual(Dictee.ajouter("abc", "def", max: 5), "abc d")
    }
}
