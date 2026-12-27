import XCTest
@testable import ScolIACore

/// Mes liens à confirmer (famille) : miroir de `LiensEnAttenteTest.kt`.
final class LiensEnAttenteTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: role == "eleve" ? "el1" : nil, passkeyCount: 1, portee: "complete")
    }

    func l(_ id: String, _ prenom: String, _ initiale: String, _ lien: String, _ le: String = "2026-12-20T10:00:00Z") -> LienEnAttente {
        LienEnAttente(id: id, elevePrenom: prenom, eleveInitiale: initiale, lien: lien, demandeLe: le)
    }

    func testLibelleCompletEtDegrade() {
        XCTAssertEqual(LiensEnAttente.libelle(l("1", "Léa", "M", "mère")), "Vous êtes déclaré(e) responsable de Léa M. (mère)")
        XCTAssertEqual(LiensEnAttente.libelle(l("1", "Léa", "m.", "mère")), "Vous êtes déclaré(e) responsable de Léa M. (mère)")
        XCTAssertEqual(LiensEnAttente.libelle(l("1", "Léa", "", "")), "Vous êtes déclaré(e) responsable de Léa")
        XCTAssertEqual(LiensEnAttente.libelle(l("1", "", "", "")), "Vous êtes déclaré(e) responsable de un élève")
        XCTAssertEqual(LiensEnAttente.libelleBouton("Confirmer", l("1", "Léa", "", "")), "Confirmer : Vous êtes déclaré(e) responsable de Léa")
    }

    func testTriParAncienneteEtPrenom() {
        let v = [l("c", "Zoé", "", "", "2026-12-22T00:00:00Z"), l("b", "Tom", "", "", "2026-12-20T00:00:00Z"), l("a", "Léa", "", "", "2026-12-20T00:00:00Z")]
        XCTAssertEqual(LiensEnAttente.trier(v).map(\.id), ["a", "b", "c"])
    }

    func testRepondreEnvoieLeBonCorps() async throws {
        let s = FauxServeur(["POST /dossier/mes-liens-en-attente/l1/reponse": (204, "")])
        try await client(s).repondreLienEnAttente("l1", accepter: true, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"accepter":true}"#)
        try await client(s).repondreLienEnAttente("l1", accepter: false, cle: "k2")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"accepter":false}"#)
        XCTAssertTrue(LiensEnAttente.messageIssue(true).hasPrefix("Lien confirmé"))
        XCTAssertTrue(LiensEnAttente.messageIssue(false).hasPrefix("Demande refusée"))
        XCTAssertTrue(LiensEnAttente.intention("l1", accepter: true).hasPrefix(LiensEnAttente.familleIntention))
        XCTAssertNotEqual(LiensEnAttente.intention("l1", accepter: true), LiensEnAttente.intention("l1", accepter: false))
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.liensEnAttente))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.liensEnAttente))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.liensEnAttente))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("liens_en_attente", cas: [
            "liste": { _ = try await $0.mesLiensEnAttente() },
            "reponse": { try await $0.repondreLienEnAttente("l1", accepter: true) },
        ])
    }
}
