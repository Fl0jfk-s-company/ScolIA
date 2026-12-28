import XCTest
@testable import ScolIACore

/// Accueil (socle 14, AC8), miroir de `AppelParentTest.kt`.
final class AppelParentTests: XCTestCase {
    func testSaisieEtCorps() {
        XCTAssertNotNil(AppelParent.erreur(debutJour: "2027-03-08", finJour: "", debutHeure: "", finHeure: "", motif: "maladie", nom: " ", commentaire: ""))
        XCTAssertNotNil(AppelParent.erreur(debutJour: "2027-03-08", finJour: "2027-03-07", debutHeure: "", finHeure: "", motif: "maladie", nom: "Mme Granger", commentaire: ""))
        let c = AppelParent.corps(eleveId: "e", debutJour: "2027-03-08", finJour: "", debutHeure: "08:00", finHeure: "", motif: "maladie", nom: " Mme Granger ", qualite: "", commentaire: "")
        XCTAssertEqual(c?.finJour, "2027-03-08")
        XCTAssertEqual(c?.debutHeure, "08:00:00")
        XCTAssertEqual(c?.declarantNom, "Mme Granger")
        XCTAssertNil(c?.declarantQualite)
    }

    func testMotifSystemeJamaisPropose() {
        XCTAssertEqual(AppelParent.motifsProposes([MotifAccueil(code: "appel", libelle: "A"), MotifAccueil(code: "maladie", libelle: "M")]).map(\.code), ["maladie"])
    }
}
