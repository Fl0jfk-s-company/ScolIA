import XCTest
@testable import ScolIACore

/// Réceptions d'achats mobile (socle 48, CG-M1) : miroir d'`AchatsTest.kt`.
final class AchatsTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testLaReceptionCompleteReprendLeResteARecevoir() async throws {
        let s = FauxServeur([
            "GET /comptabilite/achats/commandes?etat=emise": (200, #"[{"id":"c1","numero":"BC-1","fournisseur_nom":"Papeterie","objet":"Ramettes","etat":"emise","date_livraison_prevue":null,"lieu_livraison":null,"total_ttc_centimes":15005}]"#),
            "GET /comptabilite/achats/commandes/c1": (200, #"""
            {"commande":{"id":"c1","numero":"BC-1","fournisseur_nom":"Papeterie","objet":"Ramettes","etat":"partielle","date_livraison_prevue":null,"lieu_livraison":null,"total_ttc_centimes":15005},
             "lignes":[{"id":"l1","designation":"Ramette","quantite":10,"unite":"u","reste_a_recevoir":4},{"id":"l2","designation":"Stylos","quantite":5,"unite":"u","reste_a_recevoir":0}]}
            """#),
            "POST /comptabilite/achats/commandes/c1/receptions": (201, #"{"commande_etat":"recue","alertes":[]}"#),
        ])
        let c = client(s)
        let l = try await c.commandesAchats("emise")
        XCTAssertTrue(Achats.receptionnable(l[0]))
        let d = try await c.detailCommandeAchat("c1")
        let corps = try XCTUnwrap(Achats.receptionComplete(d, jour: "2026-12-18"))
        XCTAssertEqual(corps.lignes.map(\.commandeLigneId), ["l1"])
        XCTAssertEqual(corps.lignes[0].quantiteConforme, 4)
        let r = try await c.recevoirCommandeAchat("c1", corps, cle: "k9")
        XCTAssertEqual(r.commandeEtat, "recue")
        XCTAssertTrue(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8)?.contains(#""date_reception":"2026-12-18""#) == true)
        let vide = DetailCommandeAchat(commande: d.commande, lignes: [LigneCommandeAchat(id: "l", designation: "x", resteARecevoir: 0)])
        XCTAssertNil(Achats.receptionComplete(vide, jour: "2026-12-18"))
    }

    func testLesAchatsSeMontrentSelonLesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "achats.receptionner", portee: "etablissement")]).contient(.achats))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "achats.valider", portee: "etablissement")]).contient(.achats))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.achats))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.achats))
        XCTAssertEqual(Achats.prefixeChemins, "/comptabilite/achats/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("receptions_achats", cas: [
            "commandes": { _ = try await $0.commandesAchats("emise") },
            "detail_commande": { _ = try await $0.detailCommandeAchat("c1") },
        ])
    }
}
