import XCTest
@testable import ScolIACore

final class CorrectionAppelTests: XCTestCase {
    func testLesMinutesVontDe1A600() {
        XCTAssertEqual(CorrectionAppel.minutes(" 7 "), 7)
        XCTAssertNil(CorrectionAppel.minutes("0"))
        XCTAssertNil(CorrectionAppel.minutes("601"))
        XCTAssertNil(CorrectionAppel.minutes("dix"))
        XCTAssertNil(CorrectionAppel.minutes(""))
    }
}
