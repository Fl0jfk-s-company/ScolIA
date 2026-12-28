import XCTest
@testable import ScolIACore

/// Accueil, main courante (socle 14, lot AC6) : miroir de `MainCouranteTest.kt`.
final class MainCouranteTests: XCTestCase {
    func testSaisieNettoyeeEtBornee() {
        XCTAssertNotNil(MainCourante.erreurTexte(" \n "))
        XCTAssertNotNil(MainCourante.erreurTexte(String(repeating: "a", count: 501)))
        XCTAssertNil(MainCourante.erreurTexte("Portail forcé"))
        let c = MainCourante.corps("incident", " Portail\nforcé ", ["police", "eleve"], "")
        XCTAssertEqual(c.texte, "Portail forcé")
        XCTAssertEqual(c.personnes, ["eleve", "police"])
        XCTAssertNil(c.transmisA)
    }
}
