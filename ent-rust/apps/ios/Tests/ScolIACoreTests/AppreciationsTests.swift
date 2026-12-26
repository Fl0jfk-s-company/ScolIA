import XCTest
@testable import ScolIACore

/// Appréciations de bulletin par cours : miroir de `AppreciationsTest.kt`.
final class AppreciationsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func appr(_ etat: String, version: Int = 2, texte: String = "Bien.", limite: Int = 300) -> AppreciationBulletin {
        AppreciationBulletin(id: "a1", periodeId: "p1", eleveId: "e1", coursId: "c1", texte: texte, etat: etat, version: version, deMoi: true,
                             longueur: texte.count, limite: limite)
    }

    func ligne(_ app: AppreciationBulletin? = nil, ouverte: Bool = true, autre: Bool = false, m: Int64? = 14250) -> LigneSerieAppreciation {
        LigneSerieAppreciation(eleveId: "e1", nom: "Martin", prenom: "Léa", moyenneM: m, nbComptees: 4, etatPeriode: "ouverte",
                               saisieOuverte: ouverte, appreciation: app, brouillonDUnAutre: autre)
    }

    func serie(_ l: [LigneSerieAppreciation], peut: Bool = true) -> SerieAppreciations {
        SerieAppreciations(coursId: "c1", periodeId: "p1", libelle: "Maths 3e A", peutSaisir: peut, limite: 300, eleves: l)
    }

    let brut = #"{"cours_id":"c1","periode_id":"p1","libelle":"Maths 3e A","peut_saisir":true,"limite":300,"eleves":[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","moyenne_m":14250,"nb_comptees":4,"etat_periode":"ouverte","saisie_ouverte":true,"appreciation":{"id":"a1","periode_id":"p1","eleve_id":"e1","type":"cours","cours_id":"c1","texte":"Bien.","etat":"validee","version":3,"aide_ia":false,"de_moi":true,"maj_le":"2026-12-24T10:00:00Z","longueur":5,"limite":300},"brouillon_d_un_autre":false,"controles":[{"code":"identique","message":"Même texte qu'un autre élève."}]},{"eleve_id":"e2","nom":"Petit","prenom":"Tom","moyenne_m":null,"nb_comptees":0,"saisie_ouverte":false,"appreciation":null,"brouillon_d_un_autre":true,"controles":[]}]}"#

    func testLectureEtEtats() async throws {
        let s = FauxServeur(["GET /eva/v6/cours/c1/serie?periode_id=p1": (200, brut)])
        let r = try await client(s).serieAppreciations(coursId: "c1", periodeId: "p1")
        XCTAssertEqual(Appreciations.libelleEtat(r.eleves[0]), "Validée")
        XCTAssertEqual(Appreciations.libelleEtat(r.eleves[1]), "Brouillon d'un collègue")
        XCTAssertEqual(Appreciations.libelleEtat(ligne()), "Sans appréciation")
        XCTAssertEqual(Appreciations.libelleEtat(ligne(appr("brouillon"))), "Brouillon")
        XCTAssertEqual(Appreciations.moyenne(r.eleves[0]), "14,25")
        XCTAssertEqual(Appreciations.moyenne(r.eleves[1]), "—")
        XCTAssertEqual(Appreciations.nomComplet(r.eleves[0]), "Léa Martin")
        XCTAssertEqual(Appreciations.resume(r), "1 appréciation validée sur 2.")
        XCTAssertEqual(Appreciations.resume(serie([])), "Aucun élève dans ce cours sur la période.")
        XCTAssertTrue(Appreciations.peutEcrire(r, r.eleves[0]))
        XCTAssertFalse(Appreciations.peutEcrire(r, r.eleves[1]))
        XCTAssertFalse(Appreciations.peutEcrire(serie([ligne()], peut: false), ligne()))
        XCTAssertEqual(r.eleves[0].controles.first?.message, "Même texte qu'un autre élève.")
    }

    func testControleDeSaisieEtLimite() {
        XCTAssertEqual(Appreciations.erreur("  \n ", limite: 300), Appreciations.texteRequis)
        XCTAssertNil(Appreciations.erreur("Bon trimestre.", limite: 300))
        XCTAssertEqual(Appreciations.erreur("12345678901", limite: 10), "Au plus 10 caractères (11 saisis).")
        XCTAssertNil(Appreciations.erreur(String(repeating: "x", count: 500), limite: 0))
        XCTAssertEqual(Appreciations.limite(serie([]), ligne()), 300)
        XCTAssertEqual(Appreciations.limite(serie([]), ligne(appr("brouillon", limite: 250))), 250)
        XCTAssertEqual(Appreciations.texteInitial(ligne(appr("brouillon"))), "Bien.")
        XCTAssertEqual(Appreciations.texteInitial(ligne()), "")
    }

    func testSaisirEnvoieLeBonCorps() async throws {
        let rep = #"{"appreciation":{"id":"a1","etat":"validee","version":3},"controles":[]}"#
        let s = FauxServeur(["POST /eva/v6/appreciations": (200, rep)])
        let l = ligne(appr("brouillon", version: 2))
        let c = Appreciations.corps(serie([l]), l, texte: "  Bon travail. \r\n", valider: true)
        let r = try await client(s).saisirAppreciation(c, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8),
                       #"{"cours_id":"c1","eleve_id":"e1","periode_id":"p1","texte":"Bon travail.","type":"cours","valider":true,"version_attendue":2}"#)
        XCTAssertEqual(Appreciations.libelleEnregistree(r), "Appréciation validée.")
        XCTAssertEqual(Appreciations.libelleEnregistree(AppreciationEnregistree(appreciation: appr("brouillon"))), "Brouillon enregistré.")
        XCTAssertNil(Appreciations.corps(serie([ligne()]), ligne(), texte: "Texte", valider: false).versionAttendue)
    }

    func testIntentionSuitLaSaisie() {
        let s = serie([ligne()])
        let a = Appreciations.corps(s, ligne(), texte: "Texte", valider: false)
        let b = Appreciations.corps(s, ligne(), texte: "Autre texte", valider: false)
        let c = Appreciations.corps(s, ligne(), texte: "Texte", valider: true)
        XCTAssertNotEqual(Appreciations.intention(a), Appreciations.intention(b))
        XCTAssertNotEqual(Appreciations.intention(a), Appreciations.intention(c))
        XCTAssertEqual(Appreciations.intention(a), Appreciations.intention(a))
        XCTAssertTrue(Appreciations.intention(a).hasPrefix(Appreciations.familleIntention))
    }

    func testLeModuleSeMontreAuProfesseur() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "notes.saisir", portee: "mes_classes")]).contient(.appreciations))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.appreciations))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "notes.saisir", portee: "mes_classes")]).contient(.appreciations))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let l = ligne(appr("brouillon"))
        let s = serie([l])
        try await ContratModule.verifier("appreciations", cas: [
            "serie": { _ = try await $0.serieAppreciations(coursId: "c1", periodeId: "p1") },
            "saisie": { _ = try await $0.saisirAppreciation(Appreciations.corps(s, l, texte: "Texte", valider: false)) },
        ])
    }
}
