import XCTest
@testable import ScolIACore

/// Socle 11, lot MB3b : consultation et acceptation d'une invitation d'agent (miroir de `InvitationAgentTest.kt`).
private final class Serveur: Transport, @unchecked Sendable {
    let corps: Data
    var recues: [RequeteHttp] = []
    init(_ texte: String) { corps = Data(texte.utf8) }
    func executer(_ r: RequeteHttp) async throws -> ReponseHttp {
        recues.append(r)
        return ReponseHttp(statut: 200, corps: corps)
    }
}

final class InvitationAgentTests: XCTestCase {
    let jeton = String(repeating: "ab", count: 48)
    private func client(_ s: Serveur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "session" })
    }

    func testApercuSansSessionEtSansEffet() async throws {
        let s = Serveur(#"{"etablissement_id":"e1","canal":"email","profil":"enseignant","expire_le":"2027-03-01T00:00:00Z","identite_existante":true,"avant_arrivee":false}"#)
        let a = try await client(s).consulterInvitationAgent(jeton: jeton)
        XCTAssertEqual(a.profil, "enseignant")
        XCTAssertTrue(a.identiteExistante)
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.methode, "POST")
        XCTAssertTrue(r.url.absoluteString.hasSuffix("/invitations/personnel/consulter"))
        XCTAssertFalse(r.entetes.keys.contains { $0.lowercased() == "authorization" })
    }

    func testCreationEnvoieLeMotDePasseSansConfirmation() async throws {
        let s = Serveur(#"{"resultat":"compte_cree","etablissement_id":"e1","passkey_a_enroler":true,"avant_arrivee":false,"casquettes":["principale"]}"#)
        let r = try await client(s).accepterInvitationAgent(jeton: jeton, InvitationAgentAcceptation(motDePasse: "motdepasse-long-1"))
        XCTAssertEqual(r.resultat, "compte_cree")
        XCTAssertTrue(r.passkeyAEnroler)
        let q = try XCTUnwrap(s.recues.first)
        XCTAssertFalse(q.entetes.keys.contains { $0.lowercased() == "authorization" })
        let corps = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(q.corps)) as? [String: Any])
        XCTAssertEqual(corps["mot_de_passe"] as? String, "motdepasse-long-1")
        XCTAssertEqual(corps["confirmer_rattachement"] as? Bool, false)
    }

    func testRattachementExigeLaSessionEtLaConfirmationExplicite() async throws {
        let s = Serveur(#"{"resultat":"identite_rattachee","etablissement_id":"e1"}"#)
        _ = try await client(s).accepterInvitationAgent(jeton: jeton, InvitationAgentAcceptation(confirmerRattachement: true), authentifie: true)
        let q = try XCTUnwrap(s.recues.first)
        XCTAssertTrue(q.entetes.keys.contains { $0.lowercased() == "authorization" })
        let corps = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(q.corps)) as? [String: Any])
        XCTAssertEqual(corps["confirmer_rattachement"] as? Bool, true)
    }

    func testJamaisDeSecretDansLesJournaux() {
        let a = InvitationAgentAcceptation(motDePasse: "motdepasse-long-1")
        XCTAssertFalse(a.description.contains("motdepasse"))
    }
}
