import XCTest
@testable import ScolIACore

/// Accueil, vérification d'une carte de retrait (socle 4, A5), miroir de `CarteRetraitTest.kt`.
final class CarteRetraitTests: XCTestCase {
    let code = "ABCDEFGHJKLMNPQRSTUV"

    func testCodeNormaliseCommeLeServeur() {
        XCTAssertEqual(CarteRetrait.normaliser(" abcd-efgh jklm-npqr-stuv "), code)
        XCTAssertNil(CarteRetrait.normaliser("ABC"))
        XCTAssertNil(CarteRetrait.normaliser("0BCDEFGHJKLMNPQRSTUV"))
    }

    func testVerifierEnvoieLeCodeDansLeCorps() async throws {
        let json = #"{"eleve_id":"e","eleve_nom":"Roy","eleve_prenom":"Léa","classe":"6A","personne_id":"p","personne_nom":"Roy","personne_prenom":"Ana","relation":"tante","verdict":"interdite","absent_ce_matin":true,"en_sortie":false,"prevenu":false,"acces_interdit":false}"#
        let s = FauxServeur(["POST /accueil/cartes-retrait/verifier": (200, json)])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" })
        let v = try await c.verifierCarteRetrait(code)
        XCTAssertFalse(CarteRetrait.autorisee(v))
        XCTAssertEqual(CarteRetrait.alertes(v), ["Noté absent ce matin."])
        XCTAssertFalse(s.recues.first?.url.absoluteString.contains(code) ?? true)
    }
}
