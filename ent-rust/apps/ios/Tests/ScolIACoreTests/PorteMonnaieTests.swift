import XCTest
@testable import ScolIACore

/// Porte-monnaie de cantine (socle 25, P9), miroir de `PorteMonnaieTest.kt`.
final class PorteMonnaieTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLesElevesEtLesFamilles() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.porteMonnaie))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.porteMonnaie))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.porteMonnaie))
    }

    func testDecodeOrdonneEtNeBloqueJamais() async throws {
        let s = FauxServeur([
            "GET /paiements/mon-porte-monnaie": (200, #"[{"eleve_id":"e2","eleve_libelle":"Zoé Martin","solde_centimes":2500,"etat":"ok","mouvements":[],"champ_futur":1},{"eleve_id":"e1","eleve_libelle":"Léo Martin","solde_centimes":-1250,"etat":"sous_plancher","mouvements":[{"id":"m1","nature":"recharge","montant_centimes":2000,"jour":"2026-09-01","moyen":"cheque","annule":true,"solde_apres_centimes":-800}]}]"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let l = try await c.monPorteMonnaie()
        XCTAssertEqual(l.count, 2)
        let o = PorteMonnaie.ordonnes(l)
        XCTAssertEqual(o.first?.eleveLibelle, "Léo Martin")
        XCTAssertTrue(PorteMonnaie.enAlerte(o[0]))
        XCTAssertTrue(PorteMonnaie.libelleEtat("sous_plancher").contains("le repas reste servi"))
        XCTAssertTrue(l.first { $0.eleveId == "e2" }!.mouvements.isEmpty)
        XCTAssertEqual(PorteMonnaie.libelleMouvement(o[0].mouvements[0]), "Recharge (chèque) (annulée)")
    }
}
