import XCTest
@testable import ScolIACore

final class MessagerieComplementsTests: XCTestCase {
    func testLeFluxNeRelitQueLeFilConcerne() {
        let f = FluxMessages(curseur: "c", fils: [FluxFil(filId: "a")])
        XCTAssertTrue(MessagerieComplements.aRelire(f, filOuvert: nil))
        XCTAssertTrue(MessagerieComplements.aRelire(f, filOuvert: "a"))
        XCTAssertFalse(MessagerieComplements.aRelire(f, filOuvert: "b"))
        XCTAssertTrue(MessagerieComplements.aRelire(FluxMessages(curseur: "c", resynchro: true), filOuvert: "b"))
    }

    func testLeTypeDUnDocumentSeLitDansSesOctets() {
        XCTAssertEqual(MessagerieComplements.typeDocument(Data("%PDF-1.7".utf8)), "application/pdf")
        XCTAssertEqual(MessagerieComplements.typeDocument(Data([1])), "application/octet-stream")
    }
}
