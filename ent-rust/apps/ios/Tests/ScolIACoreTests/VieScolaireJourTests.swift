import XCTest
@testable import ScolIACore

/// Vie scolaire du jour (socle 12, AS6 / AS14b-bis) : miroir de `VieScolaireJourTest.kt`.
final class VieScolaireJourTests: XCTestCase {
    let moi = "u-moi"
    let futur = "2999-01-01T10:00:00.123456Z"
    let passe = "2000-01-01T10:00:00Z"
    let maintenant = ISO8601DateFormatter().date(from: "2027-03-08T09:00:00Z")!

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.4.2 (build 142)", nouvelleCle: { "cle-neuve" })
    }

    func entree(_ categorie: String = "non_arrivee", alerte: String? = "a1", prisPar: String? = nil, prisJusqua: String? = nil, eleve: String? = "e1") -> EntreeFile {
        EntreeFile(cle: "k-\(categorie)", categorie: categorie, eleveId: eleve, nom: "Potter", prenom: "Harry", classe: "4B",
                   alerteId: alerte, prisPar: prisPar, prisJusqua: prisJusqua)
    }

    func testFileDuMatinDecodeeEtRequeteAvecLeJour() async throws {
        let json = #"""
        {"jour":"2027-03-08","heure_locale":"08:45:00","compteurs":{"urgence":1,"non_arrivee":1},"entrees":[
         {"cle":"b","categorie":"non_arrivee","raisons":["non_arrivee","sans_nouvelles"],"niveau":2,"rang":2,"eleve_id":"e2","nom":"Weasley","prenom":"Ron","classe":"4B","mineur":true,"vigilance":false,"depuis":"08:30:00","minutes_depuis":15,"alerte_id":"a1","contacts_joints":0,"contacts_sans_succes":2,"pris_par":null,"pris_jusqua":null},
         {"cle":"a","categorie":"urgence","raisons":["urgence"],"niveau":1,"rang":1,"eleve_id":"e1","nom":"Potter","prenom":"Harry","vigilance":true,"contacts_joints":0,"contacts_sans_succes":0}]}
        """#
        let s = FauxServeur(["GET /assiduite/file-du-matin?jour=2027-03-08": (200, json)])
        let f = try await client(s).fileDuMatin(jour: "2027-03-08")
        XCTAssertEqual(VieScolaireJour.file(f).map(\.cle), ["a", "b"], "ordre du serveur : rang")
        XCTAssertEqual(VieScolaireJour.compteurs(f), ["urgence": 1, "non_arrivee": 1])
        XCTAssertEqual(VieScolaireJour.file(f, categorie: "non_arrivee").map(\.cle), ["b"])
        let b = try XCTUnwrap(f.entrees.first { $0.cle == "b" })
        XCTAssertEqual(VieScolaireJour.detail(b), "4B · Depuis 8 h 30 (15 min) · mineur · contacts : 0 joint(s), 2 sans succès · aussi : Sans nouvelles")
        XCTAssertEqual(VieScolaireJour.nomEleve(b), "Ron Weasley")
    }

    func testFileSansJourNAjoutePasDeParametre() async throws {
        let s = FauxServeur(["GET /assiduite/file-du-matin": (200, #"{"jour":"2027-03-08","heure_locale":"08:45:00","entrees":[]}"#)])
        _ = try await client(s).fileDuMatin()
        XCTAssertEqual(s.recues.count, 1)
    }

    func testExclusDuJour() async throws {
        let s = FauxServeur(["GET /assiduite/exclus-du-jour": (200, #"{"heure_locale":"09:00:00","exclus":[{"appel_id":"p1","eleve_id":"e1","nom":"Potter","prenom":"Harry","classe":"4B","mineur":true,"depuis":"08:40:00","minutes_depuis":20,"urgent":true,"creneau_id":null}]}"#)])
        let x = try await client(s).exclusDuJour()
        let e = try XCTUnwrap(x.exclus.first)
        XCTAssertEqual(VieScolaireJour.libelleExclu(e), "Harry Potter")
        XCTAssertEqual(VieScolaireJour.detailExclu(e), "4B · exclu à 8 h 40 (20 min) · mineur · urgent : toujours pas arrivé")
    }

    func testPrendreEtTraiterEnvoientLesBonsCorpsEtLaCle() async throws {
        let alerte = #"{"id":"a1","eleve_id":"e1","kind":"non_arrivee","jour":"2027-03-08","statut":"prise","pris_par":"u-moi","pris_jusqua":"2027-03-08T09:15:00Z","cloture_code":null,"cree_le":"2027-03-08T08:50:00Z"}"#
        let s = FauxServeur(["POST /assiduite/alertes/a1/prendre": (200, alerte), "POST /assiduite/alertes/a1/traiter": (200, alerte)])
        let c = client(s)
        let r = try await c.prendreAlerte("a1", cle: "k1")
        XCTAssertEqual(r.statut, "prise")
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k1")
        _ = try await c.traiterAlerte("a1", code: "arrive")
        let corps = try JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues[1].corps)) as? [String: String]
        XCTAssertEqual(corps, ["code": "arrive"])
    }

    func testPrevenirMaintenantCorpsEtMessage() async throws {
        let s = FauxServeur(["POST /assiduite/eleves/e1/prevenir-maintenant": (200, #"{"id":"i1","avis_id":"v1","deja_fait":false,"destinataires":2,"sans_destinataire":false,"avis_retire":false}"#)])
        let r = try await client(s).prevenirMaintenant("e1", raisonCode: "eleve_en_danger")
        let corps = try JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues[0].corps)) as? [String: String]
        XCTAssertEqual(corps, ["raison_code": "eleve_en_danger"])
        XCTAssertEqual(VieScolaireJour.messagePrevenir(r), "La famille est prévenue (2 destinataires).")
        XCTAssertEqual(VieScolaireJour.messagePrevenir(ResultatPrevenir(id: "i", avisId: "v", destinataires: 1)), "La famille est prévenue (1 destinataire).")
        XCTAssertTrue(VieScolaireJour.messagePrevenir(ResultatPrevenir(id: "i", avisId: "v", dejaFait: true)).hasPrefix("Déjà fait"))
        XCTAssertTrue(VieScolaireJour.messagePrevenir(ResultatPrevenir(id: "i", avisId: "v", sansDestinataire: true)).contains("appelez la famille"))
    }

    func testVerrouJePrends() {
        let m = maintenant
        XCTAssertFalse(VieScolaireJour.peutPrendre(entree(alerte: nil), monId: moi, maintenant: m))
        XCTAssertFalse(VieScolaireJour.peutCloturer(entree(alerte: nil), monId: moi, maintenant: m))
        XCTAssertTrue(VieScolaireJour.peutPrendre(entree(), monId: moi, maintenant: m))
        let autre = entree(prisPar: "u-autre", prisJusqua: futur)
        XCTAssertTrue(VieScolaireJour.prisParUnAutre(autre, monId: moi, maintenant: m))
        XCTAssertFalse(VieScolaireJour.peutPrendre(autre, monId: moi, maintenant: m))
        XCTAssertFalse(VieScolaireJour.peutCloturer(autre, monId: moi, maintenant: m))
        XCTAssertTrue(VieScolaireJour.peutPrendre(entree(prisPar: "u-autre", prisJusqua: passe), monId: moi, maintenant: m))
        let mien = entree(prisPar: moi, prisJusqua: futur)
        XCTAssertTrue(VieScolaireJour.prisParMoi(mien, monId: moi, maintenant: m))
        XCTAssertFalse(VieScolaireJour.peutPrendre(mien, monId: moi, maintenant: m))
        XCTAssertTrue(VieScolaireJour.peutCloturer(mien, monId: moi, maintenant: m))
        XCTAssertFalse(VieScolaireJour.prisParUnAutre(entree(prisPar: "u-autre", prisJusqua: "n'importe quoi"), monId: moi, maintenant: m))
    }

    func testPrevenirSeulementPourUneLigneDEleve() {
        XCTAssertTrue(VieScolaireJour.peutPrevenir(entree()))
        XCTAssertFalse(VieScolaireJour.peutPrevenir(entree("appel_non_fait")))
        XCTAssertFalse(VieScolaireJour.peutPrevenir(entree("incoherence")))
        XCTAssertFalse(VieScolaireJour.peutPrevenir(entree(eleve: nil)))
    }

    func testLibellesListesFermeesEtIntentions() {
        XCTAssertEqual(VieScolaireJour.clotures.count, 6)
        XCTAssertFalse(VieScolaireJour.clotures.contains("corrige"), "« corrigé » est réservé au système")
        XCTAssertEqual(VieScolaireJour.raisonsPrevenir.count, 5)
        for c in VieScolaireJour.clotures { XCTAssertNotEqual(VieScolaireJour.libelleCloture(c), c) }
        for r in VieScolaireJour.raisonsPrevenir { XCTAssertNotEqual(VieScolaireJour.libelleRaisonPrevenir(r), r) }
        for c in VieScolaireJour.categories { XCTAssertNotEqual(VieScolaireJour.libelleCategorie(c), "Autre") }
        XCTAssertEqual(VieScolaireJour.intentionPrevenir("e1", "autre_urgence"), "vs-prevenir:e1:autre_urgence")
        XCTAssertNotEqual(VieScolaireJour.intentionCloturer("a1", "arrive"), VieScolaireJour.intentionCloturer("a1", "sans_suite"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("vie_scolaire_jour", cas: [
            "file_du_matin": { _ = try await $0.fileDuMatin(jour: "2027-03-08") },
            "exclus_du_jour": { _ = try await $0.exclusDuJour() },
            "prevenir_maintenant": { _ = try await $0.prevenirMaintenant("e1", raisonCode: "autre_urgence") },
        ])
    }
}
