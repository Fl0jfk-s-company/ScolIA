import XCTest
@testable import ScolIACore

final class BtsTests: XCTestCase {
    func testMiseEnForme() {
        XCTAssertEqual(MonBts.centiemes(1250), "12,50")
        XCTAssertEqual(MonBts.libelleMode("ccf"), "Contrôle en cours de formation")
        XCTAssertEqual(MonBts.libelleMode(nil), "Mode à fixer")
        XCTAssertEqual(MonBts.libelleCredits(14), "Crédits : 14 / 120")
    }
}
