import XCTest
@testable import ScolIACore

/// Orientation (socle 37) : activités, pointage, Parcoursup ; miroir de `OrientationTest.kt`.
final class OrientationSuiteTests: XCTestCase {
    private func contexte(_ profil: Profil, _ droits: [Droit] = [], enseigne: Bool = false) -> ContexteModule {
        ContexteModule(profil: profil, droits: droits, enseigne: enseigne, dejaVisibles: [])
    }

    func testVisibleDeLEleveDeLaFamilleEtDesEncadrants() {
        XCTAssertTrue(Orientation.declaration.visiblePour(contexte(.eleve)))
        XCTAssertTrue(Orientation.declaration.visiblePour(contexte(.famille)))
        XCTAssertTrue(Orientation.declaration.visiblePour(contexte(.personnel, enseigne: true)))
        XCTAssertFalse(Orientation.declaration.visiblePour(contexte(.personnel)))
    }

    func testSeulLEleveSInscritSurUneActiviteOuverteDeVolontaires() {
        let a = ActiviteEleveOrientation(id: "a1", titre: "Forum", debut: "2027-01-12T09:00:00Z", volontaires: true, ouverte: true)
        XCTAssertTrue(OrientationSuite.inscriptible(a, profil: .eleve))
        XCTAssertFalse(OrientationSuite.inscriptible(a, profil: .famille))
        let pleine = ActiviteEleveOrientation(id: "a2", titre: "Visite", debut: "2027-01-12T09:00:00Z", complet: true)
        XCTAssertEqual(OrientationSuite.etatInscription(pleine), "Complet : liste d'attente ouverte")
        XCTAssertEqual(OrientationSuite.libellePresence(nil), "Non pointé")
    }
}
