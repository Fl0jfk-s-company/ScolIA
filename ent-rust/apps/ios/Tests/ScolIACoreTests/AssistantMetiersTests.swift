import XCTest
@testable import ScolIACore

final class AssistantMetiersTests: XCTestCase {
    private func m(_ domaine: String, cible: String = "aucune", saisie: String? = nil) -> MetierIa {
        MetierIa(code: "\(domaine).x", domaine: domaine, cible: cible, saisie: saisie)
    }

    func testRegroupeSansChangerLOrdre() {
        let g = AssistantMetiers.parDomaine([m("A"), m("B"), m("A", cible: "eleve")])
        XCTAssertEqual(g.map(\.domaine), ["A", "B"])
        XCTAssertEqual(g.map(\.fonctions.count), [2, 1])
    }

    func testExigeLeChoixEtLeTexte() {
        XCTAssertNil(AssistantMetiers.demande(m("A", cible: "eleve"), cible: nil, texte: ""))
        XCTAssertNil(AssistantMetiers.demande(m("A", saisie: "Faits"), cible: nil, texte: "  "))
        XCTAssertEqual(AssistantMetiers.demande(m("A", saisie: "Faits"), cible: nil, texte: " x "), DemandeMetierIaBody(texte: "x"))
    }
}
