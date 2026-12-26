import XCTest
@testable import ScolIACore

/// Conseils de classe mobile (socle 21, EVA-08 / EVA-09) : miroir de `ConseilClasseTest.kt`.
final class ConseilClasseTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    private let conseilJson = #"{"id":"c1","classe_id":"k1","classe":"3e A","periode_id":"p1","periode_libelle":"Trimestre 1","jour":"2026-12-15","heure":"17:30:00","lieu":"Salle 12","statut":"planifie"}"#

    private var preparationJson: String {
        #"""
        {"conseil":\#(conseilJson),"periode":null,"arrondi":"centieme","moyenne_classe":12.4,
         "appreciations_manquantes":2,"appreciations_generales_manquantes":1,"peut_decider":true,
         "eleves":[
          {"eleve_id":"e1","nom":"Martin","prenom":"Léa","moyenne_generale":15.25,"appreciations_manquantes":["Histoire"],"appreciation_generale":"Bon trimestre.",
           "absences":3,"absences_non_justifiees":1,"retards":2,"sanctions":0,
           "decision":{"appreciation":"Bravo","mention":"felicitations","decision_code":"passage","avis_orientation":null,"decided_at":"2026-12-15T17:45:00Z"},
           "voeux":[{"voeu_id":"v1","avis_id":null,"rang":1,"filiere_libelle":"2de GT","avis":null,"motivation":"","reponse_famille":null}]},
          {"eleve_id":"e2","nom":"Durand","prenom":"Hugo","moyenne_generale":null,"appreciations_manquantes":[],"appreciation_generale":null,
           "absences":null,"absences_non_justifiees":null,"retards":null,"sanctions":null,"decision":null,"voeux":[],"champ_futur":true}]}
        """#
    }

    func corps(_ s: FauxServeur) -> String { String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? "" }

    func testLaPreparationSeDecodeEtSeResume() async throws {
        let s = FauxServeur([
            "GET /evaluations/conseils": (200, "[\(conseilJson)]"),
            "GET /evaluations/conseils/c1/preparation": (200, preparationJson),
        ])
        let c = client(s)
        let l = try await c.conseilsClasse()
        XCTAssertEqual(ConseilClasse.libelleConseil(l[0]), "3e A · Trimestre 1")
        XCTAssertEqual(ConseilClasse.detailConseil(l[0]), "15/12/2026 à 17h30 · Salle 12")
        XCTAssertEqual(ConseilClasse.libelleStatut("planifie"), "Planifié")
        let p = try await c.preparationConseil("c1")
        XCTAssertTrue(p.peutDecider)
        XCTAssertEqual(ConseilClasse.progression(p), "1 décision sur 2")
        XCTAssertEqual(ConseilClasse.alertes(p), ["2 appréciations de matière manquantes", "1 appréciation générale manquante"])
        XCTAssertEqual(ConseilClasse.libelleMoyenne(p.moyenneClasse), "12,40 / 20")
        let martin = p.eleves[0]
        XCTAssertEqual(ConseilClasse.nomEleve(martin), "Martin Léa")
        XCTAssertEqual(ConseilClasse.libelleMoyenne(martin.moyenneGenerale), "15,25 / 20")
        XCTAssertEqual(ConseilClasse.libelleVieScolaire(martin), "3 absences, dont 1 non justifiée · 2 retards · 0 sanction")
        XCTAssertEqual(ConseilClasse.libelleDecisionPrise(martin.decision), "Passage en classe supérieure · Félicitations")
        // Non communiqué : rien n'est inventé.
        let durand = p.eleves[1]
        XCTAssertNil(ConseilClasse.libelleVieScolaire(durand))
        XCTAssertEqual(ConseilClasse.libelleMoyenne(durand.moyenneGenerale), "Pas de moyenne")
        XCTAssertNil(ConseilClasse.libelleDecisionPrise(durand.decision))
        XCTAssertFalse(ConseilClasse.aDecision(durand))
    }

    func testUnConseilTenuFigeLesDecisionsEtUnConseilAnnuleNeSeSaisitPas() {
        func conseil(_ statut: String) -> ConseilClasseVue { ConseilClasseVue(id: "c1", jour: "2026-12-15", statut: statut) }
        let sans = EleveConseil(eleveId: "e1", nom: "Durand")
        let avec = EleveConseil(eleveId: "e2", nom: "Martin", decision: DecisionConseilVue(decidedAt: "2026-12-15T17:45:00Z"))
        XCTAssertTrue(ConseilClasse.peutSaisirDecision(conseil("planifie"), peutDecider: true, avec))
        XCTAssertTrue(ConseilClasse.peutSaisirDecision(conseil("tenu"), peutDecider: true, sans))
        XCTAssertFalse(ConseilClasse.peutSaisirDecision(conseil("tenu"), peutDecider: true, avec))
        XCTAssertTrue(ConseilClasse.peutDonnerAvis(conseil("tenu"), peutDecider: true))
        XCTAssertFalse(ConseilClasse.peutSaisirDecision(conseil("annule"), peutDecider: true, sans))
        XCTAssertFalse(ConseilClasse.peutDonnerAvis(conseil("annule"), peutDecider: true))
        XCTAssertFalse(ConseilClasse.peutSaisirDecision(conseil("planifie"), peutDecider: false, sans))
    }

    func testLesConseilsAVenirPassentAvantLesPasses() {
        func cv(_ id: String, _ jour: String, _ h: String = "17:00:00") -> ConseilClasseVue { ConseilClasseVue(id: id, classe: "3e", periodeLibelle: "T1", jour: jour, heure: h, statut: "planifie") }
        let t = ConseilClasse.conseilsTries([cv("vieux", "2026-11-01"), cv("tard", "2026-12-20"), cv("ajd-soir", "2026-12-18", "18:00:00"), cv("ajd-tot", "2026-12-18", "09:00:00"), cv("recent", "2026-12-10")], aujourdhui: "2026-12-18")
        XCTAssertEqual(t.map(\.id), ["ajd-tot", "ajd-soir", "tard", "recent", "vieux"])
    }

    func testLaDecisionNEnvoieQueCeQueLeConseilAChoisi() async throws {
        // Rien de coché, rien d'écrit : pas de corps (pas de décision par défaut).
        XCTAssertNil(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "  ", mention: nil, decision: nil, avisOrientation: ""))
        let seule = try XCTUnwrap(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "", mention: "encouragements", decision: nil, avisOrientation: ""))
        XCTAssertNil(seule.decisionCode)
        XCTAssertNil(seule.avisOrientation)
        let complete = try XCTUnwrap(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "  Bon travail ", mention: "felicitations", decision: "passage", avisOrientation: " Voie générale "))
        XCTAssertEqual(complete.appreciation, "Bon travail")
        XCTAssertEqual(complete.avisOrientation, "Voie générale")
        // Codes inconnus du serveur et textes trop longs : refusés avant l'envoi.
        XCTAssertNil(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "x", mention: "inconnue", decision: nil, avisOrientation: ""))
        XCTAssertNil(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "x", mention: nil, decision: "inconnue", avisOrientation: ""))
        XCTAssertNil(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: String(repeating: "x", count: 2001), mention: nil, decision: nil, avisOrientation: ""))
        XCTAssertNil(ConseilClasse.corpsDecision(eleveId: "e1", appreciation: "x", mention: nil, decision: nil, avisOrientation: String(repeating: "y", count: 1001)))
        let s = FauxServeur(["PUT /evaluations/conseils/c1/decisions": (200, #"{"appreciation":"Bon travail","mention":"felicitations","decision_code":"passage","avis_orientation":"Voie générale","decided_at":"2026-12-15T17:45:00Z"}"#)])
        let r = try await client(s).deciderConseil("c1", complete, cle: "k1")
        XCTAssertEqual(ConseilClasse.libelleDecisionPrise(r), "Passage en classe supérieure · Félicitations")
        let envoye = corps(s)
        XCTAssertTrue(envoye.contains(#""eleve_id":"e1""#) && envoye.contains(#""decision_code":"passage""#) && envoye.contains(#""mention":"felicitations""#))
    }

    func testLAvisSurUnVoeuExigeUnAvisChoisi() async throws {
        XCTAssertNil(ConseilClasse.corpsAvisVoeu(voeuId: "v1", avis: nil, motivation: "motif"))
        XCTAssertNil(ConseilClasse.corpsAvisVoeu(voeuId: "v1", avis: "tres_bien", motivation: "motif"))
        XCTAssertNil(ConseilClasse.corpsAvisVoeu(voeuId: "v1", avis: "favorable", motivation: String(repeating: "m", count: 1001)))
        let c = try XCTUnwrap(ConseilClasse.corpsAvisVoeu(voeuId: "v1", avis: "favorable", motivation: "  Résultats solides. "))
        XCTAssertEqual(c.motivation, "Résultats solides.")
        let s = FauxServeur(["PUT /evaluations/conseils/c1/avis-voeux": (200, #"{"voeu_id":"v1","avis_id":"a1","rang":1,"filiere_libelle":"2de GT","avis":"favorable","motivation":"Résultats solides.","reponse_famille":null}"#)])
        let r = try await client(s).avisVoeuConseil("c1", c, cle: "k2")
        XCTAssertEqual(ConseilClasse.libelleAvis(r.avis), "Favorable")
        XCTAssertTrue(corps(s).contains(#""voeu_id":"v1""#))
    }

    func testLeConseilSeMontreAuPersonnelQuiGereLesConseils() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "conseils.gerer", portee: "etablissement")]).contient(.conseilsClasse))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "notes.lire", portee: "mes_classes")]).contient(.conseilsClasse))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "e9"), droits: [Droit(action: "conseils.gerer", portee: "etablissement")]).contient(.conseilsClasse))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.conseilsClasse))
        XCTAssertEqual(ConseilClasse.prefixeChemins, "/evaluations/conseils")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("conseils_classe", cas: [
            "conseils": { _ = try await $0.conseilsClasse() },
            "preparation": { _ = try await $0.preparationConseil("c1") },
            "decision": { _ = try await $0.deciderConseil("c1", DecisionConseilCorps(eleveId: "e1", appreciation: "x"), cle: "k") },
            "avis_voeu": { _ = try await $0.avisVoeuConseil("c1", AvisVoeuCorps(voeuId: "v1", avis: "favorable", motivation: "m"), cle: "k") },
        ])
    }
}
