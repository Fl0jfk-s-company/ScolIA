import XCTest
@testable import ScolIACore

/// Espaces de travail : miroir de `EspacesTest.kt`.
final class EspacesTests: XCTestCase {
    func testRefusAvantEnvoi() {
        XCTAssertNotNil(Espaces.refus(nom: "a.doc", taille: 10))
        XCTAssertNotNil(Espaces.refus(nom: "a.pdf", taille: 0))
        XCTAssertNotNil(Espaces.refus(nom: "a.pdf", taille: Espaces.tailleMax + 1))
        XCTAssertNil(Espaces.refus(nom: "a.docx", taille: 10))
    }

    func testTailleLisible() {
        XCTAssertEqual(Espaces.tailleLisible(12), "12 octets")
        XCTAssertEqual(Espaces.tailleLisible(25_000_000), "25 Mo")
    }
}
