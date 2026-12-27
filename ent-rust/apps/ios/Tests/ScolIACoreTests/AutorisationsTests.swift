import XCTest
@testable import ScolIACore

/// Autorisations de la famille (socle 18, accords), miroir de `AutorisationsTest.kt`.
final class AutorisationsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let paris = TimeZone(identifier: "Europe/Paris")!

    let mesJson = """
    [{"eleve_id":"e1","prenom":"Léa","accords":[
      {"objet_code":"droit_image","libelle":"Droit à l'image","nature":"consentement","version_courante":3,"texte":"Photos sur le site.","texte_provisoire":false,"qualite":"titulaire","champ_futur":1,
       "usages":[{"code":"site","libelle":"Site de l'établissement","ma_decision":true,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":false,"preuve":null},
                 {"code":"presse","libelle":"Presse locale","ma_decision":false,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":false},
                 {"code":"reseaux","libelle":"Réseaux sociaux","ma_decision":null,"decide_le":null,"a_renouveler":false},
                 {"code":"video","libelle":"Vidéo","ma_decision":true,"decide_le":"2026-12-01T10:00:00Z","a_renouveler":true}]}]}]
    """

    func accord() async throws -> MonAccord {
        let s = FauxServeur(["GET /accords/mes": (200, mesJson)])
        return try await client(s).mesAccords()[0].accords[0]
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.autorisations))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.autorisations))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "autorisations.gerer", portee: "etablissement")]).contient(.autorisations))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeMesAccords() async throws {
        let s = FauxServeur(["GET /accords/mes": (200, mesJson)])
        let l = try await client(s).mesAccords()
        XCTAssertEqual(l[0].prenom, "Léa")
        XCTAssertEqual(l[0].accords[0].usages.count, 4)
        XCTAssertEqual(Autorisations.aDecider(l), 2)
    }

    func testChoixInitialCompletEtModifie() async throws {
        let a = try await accord()
        XCTAssertEqual(Autorisations.choixInitial(a), ["site": true, "presse": false])
        XCTAssertFalse(Autorisations.complet(a, Autorisations.choixInitial(a)))
        var tout = Autorisations.choixInitial(a)
        tout["reseaux"] = false; tout["video"] = true
        XCTAssertTrue(Autorisations.complet(a, tout))
        XCTAssertTrue(Autorisations.modifie(a, tout))
        let vide = MonAccord(objetCode: "x", libelle: "x")
        XCTAssertFalse(Autorisations.complet(vide, [:]))
        let stable = MonAccord(objetCode: "x", libelle: "x", usages: Array(a.usages.prefix(2)))
        XCTAssertFalse(Autorisations.modifie(stable, Autorisations.choixInitial(stable)))
        XCTAssertTrue(Autorisations.modifie(stable, ["site": false, "presse": false]))
    }

    func testLibellesEtRetrait() async throws {
        let a = try await accord()
        let u = a.usages
        XCTAssertEqual(Autorisations.libelleUsage(u[0], fuseau: paris), "Accordé le 01/12/2026")
        XCTAssertEqual(Autorisations.libelleUsage(u[1], fuseau: paris), "Refusé le 01/12/2026")
        XCTAssertEqual(Autorisations.libelleUsage(u[2], fuseau: paris), "À décider")
        XCTAssertEqual(Autorisations.libelleUsage(u[3], fuseau: paris), "À renouveler")
        XCTAssertTrue(Autorisations.retraitPossible(a))
        XCTAssertFalse(Autorisations.retraitPossible(MonAccord(objetCode: "x", libelle: "x", usages: Array(u[1...2]))))
    }

    func testDeciderEnvoieLesChoixEtLaCle() async throws {
        let s = FauxServeur(["POST /accords/decider": (200, #"{"decision_id":"d1","decision":"partielle","qualite":"titulaire","version":3,"usages":[["site",true]]}"#)])
        let a = try await accord()
        let choix = ["site": true, "presse": false, "reseaux": false, "video": true]
        let corps = Autorisations.corps(a, eleveId: "e1", choix)
        let r = try await client(s).deciderAccord(corps, cle: "k1")
        XCTAssertEqual(r.decisionId, "d1")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(j["objet_code"] as? String, "droit_image")
        XCTAssertEqual(j["eleve_id"] as? String, "e1")
        let u = try XCTUnwrap(j["usages"] as? [[String: Any]])
        XCTAssertEqual(u.map { $0["code"] as? String }, ["site", "presse", "reseaux", "video"])
        XCTAssertEqual(Autorisations.intentionDecider(corps), Autorisations.intentionDecider(Autorisations.corps(a, eleveId: "e1", choix)))
        var autre = choix; autre["presse"] = true
        XCTAssertNotEqual(Autorisations.intentionDecider(corps), Autorisations.intentionDecider(Autorisations.corps(a, eleveId: "e1", autre)))
    }

    func testRetirerToutLAccordSansListeDUsages() async throws {
        let s = FauxServeur(["POST /accords/retirer": (200, #"{"decision_id":"d2","decision":"retire","qualite":"titulaire","version":3,"usages":[]}"#)])
        let a = try await accord()
        _ = try await client(s).retirerAccord(Autorisations.corpsRetrait(a, eleveId: "e1"), cle: "k2")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues.first?.corps)) as? [String: Any])
        XCTAssertEqual(Set(j.keys), ["objet_code", "eleve_id"])
        XCTAssertEqual(Autorisations.libelleResultat(retrait: true), "Votre accord est retiré.")
    }

    func testTraductionFrancaisParDefautEtSignatureS2() {
        let fr = MonAccord(objetCode: "droit_image", libelle: "Image", texte: "Photos sur le site.")
        XCTAssertFalse(Autorisations.seSigne(fr))
        XCTAssertEqual(Autorisations.langueInitiale(fr), "fr")
        let t = MonAccord(objetCode: "droit_image", libelle: "Image", texte: "Photos sur le site.", preuveMin: "S2", traductions: [TraductionAccord(langue: "en", texte: "Photos on the website.")], languePreferee: "en")
        XCTAssertTrue(Autorisations.seSigne(t))
        XCTAssertEqual(Autorisations.langueInitiale(t), "en")
        XCTAssertEqual(Autorisations.texte(t, langue: "en"), "Photos on the website.")
        XCTAssertEqual(Autorisations.texte(t, langue: "fr"), "Photos sur le site.")
    }
}
