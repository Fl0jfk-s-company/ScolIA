import XCTest
@testable import ScolIACore

/// « Je voudrais parler à quelqu'un » (socle 36, SO4), côté élève, miroir de `ParlerQuelquunTest.kt`.
final class ParlerQuelquunTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let demandes = """
    [{"id":"d1","destinataire_type":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z","prise_le":"2026-12-10T10:30:00Z","cloturee_le":null,
      "reponses":[{"le":"2026-12-10T11:00:00Z","texte":"Passe me voir jeudi."}],
      "rendez_vous":[{"id":"r1","debut":"2026-12-17T10:00:00Z","fin":"2026-12-17T10:30:00Z","etat":"propose"}]},
     {"id":"d2","destinataire_type":"cpe","pour_camarade":true,"le":"2026-12-12T08:00:00Z","prise_le":null,"cloturee_le":null,"reponses":[],"rendez_vous":[]}]
    """

    func testModulePourLEleveQuiALeDroit() {
        let droits = [Droit(action: "suivi.demande.emettre", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: droits).contient(.parler))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.parler))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droits).contient(.parler))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: droits).contient(.parler))
    }

    func testLectureDesDemandesStatutEtRendezVous() async throws {
        let s = FauxServeur(["GET /suivi/demandes/mes-demandes": (200, demandes)])
        let l = ParlerQuelquun.ordonner(try await client(s).mesDemandesSuivi())
        XCTAssertEqual(l.map(\.id), ["d2", "d1"])
        XCTAssertEqual(ParlerQuelquun.titre(l[0]), "La vie scolaire (CPE) · pour un camarade")
        XCTAssertEqual(ParlerQuelquun.statut(l[0]), "Envoyée, pas encore lue")
        XCTAssertEqual(ParlerQuelquun.statut(l[1]), "Lue le 10/12/2026 à 11:30")
        let rdv = l[1].rendezVous[0]
        XCTAssertTrue(ParlerQuelquun.repondable(rdv))
        XCTAssertEqual(ParlerQuelquun.libelleRdv(rdv), "Rendez-vous le 17/12/2026 à 11:00 (à confirmer)")
    }

    func testAucunMotifEtControles() {
        XCTAssertNil(ParlerQuelquun.erreur(destinataire: "psy", adulteChoisi: false, message: ""))
        XCTAssertEqual(ParlerQuelquun.erreur(destinataire: "adulte_confiance", adulteChoisi: false, message: ""), "Choisis l'adulte de confiance dans la liste.")
        XCTAssertNil(ParlerQuelquun.erreur(destinataire: "adulte_confiance", adulteChoisi: true, message: "ok"))
        XCTAssertEqual(ParlerQuelquun.erreur(destinataire: "psy", adulteChoisi: false, message: String(repeating: "a", count: 5_001)), "Le message est trop long.")
        let c = ParlerQuelquun.corps(destinataire: "psy", adulteId: "agent-1", pourCamarade: false, message: "  ")
        XCTAssertNil(c.message)
        XCTAssertNil(c.destinataireAgentId)
        XCTAssertEqual(ParlerQuelquun.corps(destinataire: "adulte_confiance", adulteId: "agent-1", pourCamarade: true, message: " Salut ").destinataireAgentId, "agent-1")
        XCTAssertEqual(ParlerQuelquun.corps(destinataire: "adulte_confiance", adulteId: "agent-1", pourCamarade: true, message: " Salut ").message, "Salut")
        XCTAssertFalse(ParlerQuelquun.destinatairesProposes(avecAdultes: false).contains { $0.code == "adulte_confiance" })
        XCTAssertTrue(ParlerQuelquun.destinatairesProposes(avecAdultes: true).contains { $0.code == "adulte_confiance" })
        XCTAssertEqual(ParlerQuelquun.urgence.first?.code, "15")
    }

    func testEnvoiDeLaDemandeEtReponseAuRendezVous() async throws {
        let s = FauxServeur([
            "POST /suivi/demandes": (201, #"{"id":"d9"}"#),
            "POST /suivi/rdv/r1/reponse": (204, ""),
        ])
        let c = client(s)
        let cree = try await c.faireDemandeSuivi(ParlerQuelquun.corps(destinataire: "psy", adulteId: nil, pourCamarade: false, message: "Bonjour"), cle: "k1")
        XCTAssertEqual(cree.id, "d9")
        try await c.repondreRdvSuivi("r1", accepter: true, cle: "k2")
        XCTAssertEqual(s.recues.count, 2)
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["destinataire_type"] as? String, "psy")
        let j1 = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: Any]
        XCTAssertEqual(j1["accepter"] as? Bool, true)
    }
}
