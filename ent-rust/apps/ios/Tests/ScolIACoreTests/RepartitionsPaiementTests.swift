import XCTest
@testable import ScolIACore

/// « Répartition de paiement » (socle 24, famille) : miroir de `RepartitionsPaiementTest.kt`.
final class RepartitionsPaiementTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let liste = #"[{"groupe_id":"g2","eleve_id":"e2","eleve_prenom":"Zoé","categorie":"restauration","date_effet":"2026-11-01","mes_parts":[{"compte_id":"c1","libelle":"Compte Martin","part_bps":3333,"rang":1}],"autres_payeurs":2},{"groupe_id":"g1","eleve_id":"e1","eleve_prenom":"Léa","categorie":"scolarite","date_effet":"2026-10-01","mes_parts":[{"compte_id":"c1","libelle":"Compte Martin","part_bps":5000,"rang":1}],"autres_payeurs":1}]"#

    func testLectureTriEtPhrases() async throws {
        let s = FauxServeur(["GET /finances/famille/designations-a-accepter": (200, liste)])
        let l = RepartitionsPaiement.trier(try await client(s).designationsAAccepter())
        XCTAssertEqual(l.map(\.groupeId), ["g1", "g2"])
        XCTAssertEqual(RepartitionsPaiement.titre(l[0]), "Léa · Scolarité à partir du 01/10/2026")
        XCTAssertEqual(RepartitionsPaiement.pourcentage(l[0].mesParts[0].partBps), "50 %")
        XCTAssertEqual(RepartitionsPaiement.pourcentage(3333), "33,33 %")
        XCTAssertEqual(RepartitionsPaiement.pourcentage(5050), "50,5 %")
        XCTAssertEqual(RepartitionsPaiement.pourcentage(1), "0,01 %")
        XCTAssertEqual(RepartitionsPaiement.phraseAutresPayeurs(1), "1 autre payeur est désigné dans cette répartition.")
        XCTAssertEqual(RepartitionsPaiement.phraseAutresPayeurs(2), "2 autres payeurs sont désignés dans cette répartition.")
        XCTAssertEqual(RepartitionsPaiement.phraseAutresPayeurs(0), "Vous êtes le seul payeur désigné.")
        XCTAssertEqual(RepartitionsPaiement.libelleCategorie("autre_chose"), "autre chose")
    }

    func testAccepterEtRefuser() async throws {
        let s = FauxServeur([
            "POST /finances/designations/g1/accepter": (200, #"{"groupe_id":"g1","statut":"en_attente","consequences_proposees":0}"#),
            "POST /finances/designations/g2/refuser": (200, #"{"groupe_id":"g2","statut":"en_attente","consequences_proposees":0}"#),
        ])
        let c = client(s)
        let r = try await c.accepterDesignation("g1", cle: "k1")
        XCTAssertEqual(r.statut, "en_attente")
        XCTAssertTrue(RepartitionsPaiement.phraseReponse(accepte: true, statut: r.statut).contains("autres payeurs désignés"))
        XCTAssertTrue(RepartitionsPaiement.phraseReponse(accepte: true, statut: "effective").contains("tous les payeurs ont répondu"))
        _ = try await c.refuserDesignation("g2", cle: "k2")
        XCTAssertEqual(s.recues.last?.methode, "POST")
        XCTAssertEqual(RepartitionsPaiement.phraseReponse(accepte: false, statut: "en_attente"), "Répartition refusée : rien ne change, le secrétariat est prévenu.")
        XCTAssertEqual(RepartitionsPaiement.intention("accepter", "g1"), "repartition-accepter:g1")
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.repartitionsPaiement))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.repartitionsPaiement))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("repartitions_paiement", cas: [
            "liste": { _ = try await $0.designationsAAccepter() },
            "accepter": { _ = try await $0.accepterDesignation("g1") },
            "refuser": { _ = try await $0.refuserDesignation("g1") },
        ])
    }
}
