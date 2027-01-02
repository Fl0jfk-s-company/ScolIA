import XCTest
@testable import ScolIACore

final class AvisFamilleTests: XCTestCase {
    private func passage(_ information: String) -> PassageJour {
        // Le serveur rend toujours `visible_famille` à faux : le bouton n'en dépend pas.
        PassageJour(id: "1", nom: "Durand", prenom: "Lou", classe: nil, heureArrivee: nil, visibleFamille: false, familleInformation: information)
    }

    func testAvisProposeUneSeuleFois() {
        XCTAssertTrue(GestesPersonnel.peutInformer(passage("a_informer")))
        XCTAssertFalse(GestesPersonnel.peutInformer(passage("informee")))
    }

    func testCompteRenduDitQuiAEteAvise() {
        XCTAssertEqual(GestesPersonnel.compteRenduAvis(AvisFamille(avises: ["A", "B"], personneAAviser: false)), "Avisé(s), sans détail médical : A, B.")
        XCTAssertTrue(GestesPersonnel.compteRenduAvis(AvisFamille(avises: [], personneAAviser: true)).hasPrefix("Personne n'a pu"))
        XCTAssertEqual(GestesPersonnel.compteRenduAvis(AvisFamille(avises: [], personneAAviser: false)), "L'avis avait déjà été envoyé.")
    }
}
