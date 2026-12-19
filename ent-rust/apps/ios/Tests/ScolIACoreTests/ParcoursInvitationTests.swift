import XCTest
@testable import ScolIACore

/// Miroir de `ParcoursInvitationTest.kt` (MB3c).
final class ParcoursInvitationTests: XCTestCase {
    let jeton = String(repeating: "ab01", count: 24)
    let mdp = "motdepasse-long-1"

    private func apercu(_ existante: Bool, _ canal: String) throws -> InvitationAgentApercu {
        let json = #"{"etablissement_id":"e1","canal":"\#(canal)","profil":"enseignant","expire_le":"2027-03-01T00:00:00Z","identite_existante":\#(existante),"avant_arrivee":false}"#
        return try JSONDecoder().decode(InvitationAgentApercu.self, from: Data(json.utf8))
    }

    func testJetonDeFormeExacte() {
        XCTAssertTrue(ParcoursInvitation.jetonValide(jeton))
        XCTAssertTrue(ParcoursInvitation.jetonValide(" \(jeton) "))
        XCTAssertFalse(ParcoursInvitation.jetonValide(nil))
        XCTAssertFalse(ParcoursInvitation.jetonValide(String(jeton.prefix(95))))
        XCTAssertFalse(ParcoursInvitation.jetonValide(jeton.uppercased()))
        XCTAssertFalse(ParcoursInvitation.jetonValide(String(repeating: "g", count: 96)))
        XCTAssertFalse(ParcoursInvitation.jetonValide("AbCdEf123456"))
    }

    func testParcoursSelonLApercu() throws {
        XCTAssertEqual(ParcoursInvitation.parcours(try apercu(true, "email")), .rattacher)
        XCTAssertEqual(ParcoursInvitation.parcours(try apercu(true, "qr")), .rattacher)
        XCTAssertEqual(ParcoursInvitation.parcours(try apercu(false, "email")), .creer(parQr: false))
        XCTAssertEqual(ParcoursInvitation.parcours(try apercu(false, "qr")), .creer(parQr: true))
    }

    func testCreationParEmail() {
        guard case .ok(let a) = ParcoursInvitation.saisieCreation(parQr: false, motDePasse: mdp, confirmation: mdp, email: "", nom: "") else { return XCTFail() }
        XCTAssertEqual(a.motDePasse, mdp)
        XCTAssertNil(a.email)
        XCTAssertFalse(a.confirmerRattachement)
        guard case .refus = ParcoursInvitation.saisieCreation(parQr: false, motDePasse: "court", confirmation: "court", email: "", nom: "") else { return XCTFail() }
        guard case .refus = ParcoursInvitation.saisieCreation(parQr: false, motDePasse: mdp, confirmation: mdp + "x", email: "", nom: "") else { return XCTFail() }
    }

    func testCreationParQrDemandeAdresseEtNom() {
        guard case .refus = ParcoursInvitation.saisieCreation(parQr: true, motDePasse: mdp, confirmation: mdp, email: "", nom: "Ada") else { return XCTFail() }
        guard case .refus = ParcoursInvitation.saisieCreation(parQr: true, motDePasse: mdp, confirmation: mdp, email: "a@b", nom: "Ada") else { return XCTFail() }
        guard case .refus = ParcoursInvitation.saisieCreation(parQr: true, motDePasse: mdp, confirmation: mdp, email: "a@b.fr", nom: "  ") else { return XCTFail() }
        guard case .ok(let a) = ParcoursInvitation.saisieCreation(parQr: true, motDePasse: mdp, confirmation: mdp, email: " a@b.fr ", nom: " Ada ") else { return XCTFail() }
        XCTAssertEqual(a.email, "a@b.fr")
        XCTAssertEqual(a.nomAffiche, "Ada")
    }

    func testRattachementConfirmeExplicitement() {
        let a = ParcoursInvitation.rattachement()
        XCTAssertTrue(a.confirmerRattachement)
        XCTAssertNil(a.motDePasse)
    }
}
