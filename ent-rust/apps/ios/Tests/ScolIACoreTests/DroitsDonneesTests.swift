import XCTest
@testable import ScolIACore

/// Mes droits sur mes données (famille, élève) : miroir de `DroitsDonneesTest.kt`.
final class DroitsDonneesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let liste = #"[{"id":"d1","reference":"DRT-1","recue_le":"2026-11-02","echeance_effective":"2026-12-02","etat":"close","avancement":"Close.","droits":["acces"]},{"id":"d2","reference":"DRT-2","recue_le":"2026-12-24","echeance_effective":"2027-01-24","prolongee_jusqu_au":"2027-03-24","etat":"en_cours","avancement":"En cours.","droits":["rectification","acces"]}]"#

    func testLectureTriEtLibelles() async throws {
        let s = FauxServeur(["GET /rgpd/mes-demandes": (200, liste)])
        let l = DroitsDonnees.trier(try await client(s).mesDemandesDroits())
        XCTAssertEqual(l.map(\.reference), ["DRT-2", "DRT-1"])
        XCTAssertEqual(DroitsDonnees.titre(l[0]), "DRT-2 · En cours")
        XCTAssertEqual(DroitsDonnees.detail(l[0]), "Rectification, Accès à mes données · reçue le 24/12/2026 · réponse due avant le 24/03/2027")
        XCTAssertEqual(DroitsDonnees.detail(l[1]), "Accès à mes données · reçue le 02/11/2026 · réponse due avant le 02/12/2026")
        XCTAssertEqual(DroitsDonnees.libelleEtat("inconnu"), "inconnu")
    }

    func testChoixEtCorps() {
        XCTAssertEqual(DroitsDonnees.pourQuiEleve("e1").map(\.qualite), ["soi_meme", "eleve_mineur"])
        let famille = DroitsDonnees.pourQuiFamille([(id: "e1", prenom: "Léa"), (id: "e2", prenom: "Tom")])
        XCTAssertEqual(famille.map(\.qualite), ["soi_meme", "titulaire_autorite", "titulaire_autorite"])
        XCTAssertEqual(famille[0].sujetType, "personne")
        XCTAssertNil(famille[0].sujetId)
        XCTAssertEqual(famille[1].libelle, "Pour mon enfant Léa")
        XCTAssertEqual(DroitsDonnees.erreur([]), "Cochez au moins un droit.")
        XCTAssertNil(DroitsDonnees.erreur(["acces"]))
        let c = DroitsDonnees.corps(famille[1], ["rectification", "acces", "inconnu"], "  précision \r\n ")
        XCTAssertEqual(c.droits, ["acces", "rectification"])
        XCTAssertEqual(c.perimetreTexte, "précision")
        XCTAssertNil(DroitsDonnees.corps(famille[0], ["acces"], "   ").perimetreTexte)
    }

    func testDeposerEnvoieLeBonCorps() async throws {
        let s = FauxServeur(["POST /rgpd/mes-demandes": (201, #"{"id":"d3","reference":"DRT-3","etat":"recue"}"#)])
        let c = DroitsDonnees.corps(DroitsDonnees.pourQuiFamille([(id: "e1", prenom: "Léa")])[1], ["acces"], "")
        let r = try await client(s).deposerDemandeDroits(c, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"droits":["acces"],"qualite":"titulaire_autorite","sujet_id":"e1","sujet_type":"eleve"}"#)
        XCTAssertEqual(DroitsDonnees.libelleDeposee(r), "Votre demande est enregistrée. Référence : DRT-3.")
        XCTAssertEqual(DroitsDonnees.libelleDeposee(DemandeDeposee()), "Votre demande est enregistrée.")
    }

    func testIntentionSuitLaDemande() {
        let p = DroitsDonnees.pourQuiEleve("e1")[0]
        let a = DroitsDonnees.corps(p, ["acces"], "")
        let b = DroitsDonnees.corps(p, ["acces", "effacement"], "")
        XCTAssertNotEqual(DroitsDonnees.intention(a), DroitsDonnees.intention(b))
        XCTAssertEqual(DroitsDonnees.intention(a), DroitsDonnees.intention(a))
        XCTAssertTrue(DroitsDonnees.intention(a).hasPrefix(DroitsDonnees.familleIntention))
    }

    func testLeModuleSeMontreAuxFamillesEtAuxEleves() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.droitsDonnees))
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.droitsDonnees))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.droitsDonnees))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("droits_donnees", cas: [
            "liste": { _ = try await $0.mesDemandesDroits() },
            "deposer": { _ = try await $0.deposerDemandeDroits(DepotDroitsCorps(qualite: "soi_meme", sujetType: "personne", droits: ["acces"])) },
        ])
    }
}
