import XCTest
@testable import ScolIACore

/// Assistant : message préparé, carte de confirmation, confirmation sans paramètre (miroir de `AssistantBrouillonTest.kt`).
final class AssistantBrouillonTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let carte = #"{"id":"b1","commande_code":"message.envoyer_brouillon","niveau":"N3","etat":"propose","apercu":"Objet : Réunion\nBonjour…","expire_le":"2026-12-13T21:00:00Z","elements":[],"mention":"Vous échangez avec un assistant automatique."}"#

    func testConsigneControleeEtCorpsNet() {
        XCTAssertEqual(AssistantMessage.erreurConsigne(" \n"), "Dites à l'assistant ce que le message doit contenir.")
        XCTAssertNil(AssistantMessage.erreurConsigne("Inviter à la réunion de jeudi"))
        XCTAssertEqual(AssistantMessage.erreurConsigne(String(repeating: "a", count: 4001)), "Consigne de 4000 caractères au plus.")
        let c = AssistantMessage.corps(eleveId: "e1", consigne: "  Réunion jeudi \r\n")
        XCTAssertEqual(c.consigne, "Réunion jeudi")
        XCTAssertEqual(c.eleveId, "e1")
    }

    func testPreparationPorteConsigneEtEleveSeulement() async throws {
        let s = FauxServeur(["POST /ia/messages/preparer": (200, #"{"brouillon_id":"b1","apercu":"Objet : Réunion","mention":"m"}"#)])
        let r = try await client(s).preparerMessage(AssistantMessage.corps(eleveId: "e1", consigne: "Réunion jeudi"))
        XCTAssertEqual(r.brouillonId, "b1")
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(Set(j.keys), ["consigne", "eleve_id"])
        XCTAssertEqual(j["eleve_id"], "e1")
    }

    func testCarteN3ExigeLeDeverrouillageEtNEstConfirmableQueProposee() async throws {
        let s = FauxServeur(["GET /ia/brouillons/b1": (200, carte)])
        let b = try await client(s).brouillonIa("b1")
        XCTAssertTrue(AssistantMessage.exigeDeverrouillage(b))
        XCTAssertTrue(AssistantMessage.peutConfirmer(b))
        XCTAssertFalse(AssistantMessage.peutConfirmer(BrouillonIa(id: "b1", commandeCode: "x", niveau: "N3", etat: "execute", apercu: "")))
        XCTAssertFalse(AssistantMessage.exigeDeverrouillage(BrouillonIa(id: "b1", commandeCode: "x", niveau: "N1", etat: "propose", apercu: "")))
        XCTAssertEqual(AssistantMessage.libelleEtat(b.etat), "À relire et confirmer")
    }

    func testConfirmationSansAucunParametre() async throws {
        let s = FauxServeur(["POST /ia/brouillons/b1/confirmer": (200, #"{"issue":"execute"}"#)])
        let i = try await client(s).confirmerBrouillon("b1")
        XCTAssertEqual(AssistantMessage.libelleIssue(i), AssistantMessage.envoye)
        XCTAssertTrue(s.recues[0].corps == nil || s.recues[0].corps!.isEmpty)
    }

    func testTexteModifieRenvoieUnNouvelApercuARelire() async throws {
        let s = FauxServeur(["POST /ia/brouillons/b1/confirmer": (200, #"{"issue":"refuse_reverification","nouvel_apercu":"Texte modifié"}"#)])
        let i = try await client(s).confirmerBrouillon("b1")
        XCTAssertEqual(AssistantMessage.libelleIssue(i), AssistantMessage.relire)
        XCTAssertEqual(i.nouvelApercu, "Texte modifié")
    }

    func testAbandonSansCorpsDeReponse() async throws {
        let s = FauxServeur(["POST /ia/brouillons/b1/abandonner": (204, "")])
        try await client(s).abandonnerBrouillon("b1")
        XCTAssertEqual(s.recues.count, 1)
    }

    func testRefusPasskeyRemonteEnErreur() async {
        let s = FauxServeur(["POST /ia/brouillons/b1/confirmer": (403, #"{"error":"passkey requis"}"#)])
        do {
            _ = try await client(s).confirmerBrouillon("b1")
            XCTFail("un refus doit lever une erreur")
        } catch {}
    }
}
