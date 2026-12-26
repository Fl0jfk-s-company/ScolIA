import XCTest
@testable import ScolIACore

/// « Plan de paiement » (socle 25, P6b, famille) : miroir de `PlansPaiementTest.kt`.
final class PlansPaiementTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func plan(_ id: String, _ numero: Int, _ statut: String) -> String {
        #"{"id":"\#(id)","numero":\#(numero),"foyer_id":"f1","foyer":"Martin","origine":"famille","statut":"\#(statut)","total_centimes":30000,"nb_echeances":3,"texte":"Je m'engage à payer 3 mensualités.","texte_sha256":"abc123","cree_le":"2026-10-01T08:00:00Z","signe_le":null,"motif_cloture":null,"echeances":[{"rang":1,"date_echeance":"2026-11-05","montant_centimes":10000,"manquee_le":null}]}"#
    }

    func testLectureTriEtStatuts() async throws {
        let s = FauxServeur(["GET /paiements/mes-plans": (200, "[\(plan("p1", 1, "refuse")),\(plan("p2", 2, "actif")),\(plan("p3", 3, "propose"))]")])
        let l = PlansPaiement.visibles(try await client(s).mesPlansApurement())
        XCTAssertEqual(l.map(\.id), ["p3", "p2"])
        XCTAssertTrue(PlansPaiement.aSigner(l[0]))
        XCTAssertFalse(PlansPaiement.aSigner(l[1]))
        XCTAssertEqual(PlansPaiement.libelleStatut("propose"), "Plan proposé : à lire, puis signer ou refuser")
        XCTAssertEqual(l[0].echeances.first?.montantCentimes, 10000)
    }

    func testSaisieDeLaDemande() {
        XCTAssertNil(PlansPaiement.saisie(foyerId: nil, nb: "3", premiere: "2026-11-05"))
        XCTAssertNil(PlansPaiement.saisie(foyerId: "f1", nb: "1", premiere: "2026-11-05"))
        XCTAssertNil(PlansPaiement.saisie(foyerId: "f1", nb: "37", premiere: "2026-11-05"))
        XCTAssertNil(PlansPaiement.saisie(foyerId: "f1", nb: "3", premiere: "2026-02-30"))
        XCTAssertNil(PlansPaiement.saisie(foyerId: "f1", nb: "3", premiere: "05/11/2026"))
        XCTAssertEqual(PlansPaiement.saisie(foyerId: "f1", nb: " 36 ", premiere: "2028-02-29"), DemandePlanSaisie(foyerId: "f1", nbEcheances: 36, premiereEcheance: "2028-02-29"))
        XCTAssertNil(PlansPaiement.jourValide("2027-02-29"))
    }

    func testDemanderSignerRefuser() async throws {
        let s = FauxServeur([
            "POST /paiements/mes-plans/demande": (201, plan("p9", 9, "demande")),
            "POST /paiements/mes-plans/p3/signature": (200, plan("p3", 3, "actif")),
            "POST /paiements/mes-plans/p4/refus": (200, plan("p4", 4, "refuse")),
        ])
        let c = client(s)
        let d = try await c.demanderPlan(DemandePlanSaisie(foyerId: "f1", nbEcheances: 3, premiereEcheance: "2026-11-05"), cle: "k1")
        XCTAssertEqual(d.id, "p9")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"foyer_id":"f1","nb_echeances":3,"premiere_echeance":"2026-11-05"}"#)
        let propose = PlanApurement(id: "p3", foyerId: "f1", statut: "propose", texteSha256: "abc123")
        let signe = try await c.signerPlan(propose, cle: "k2")
        XCTAssertEqual(signe.statut, "actif")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"texte_sha256":"abc123"}"#)
        let refuse = try await c.refuserPlan("p4", cle: "k3")
        XCTAssertEqual(refuse.statut, "refuse")
        XCTAssertEqual(PlansPaiement.intention("signer", "p3"), "plan-paiement-signer:p3")
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.plansPaiement))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.plansPaiement))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: []).contient(.plansPaiement))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("plans_paiement", cas: [
            "liste": { _ = try await $0.mesPlansApurement() },
            "demander": { _ = try await $0.demanderPlan(DemandePlanSaisie(foyerId: "f1", nbEcheances: 3, premiereEcheance: "2026-11-05")) },
            "signer": { _ = try await $0.signerPlan(PlanApurement(id: "p1", foyerId: "f1", statut: "propose", texteSha256: "abc123")) },
            "refuser": { _ = try await $0.refuserPlan("p1") },
        ])
    }
}
