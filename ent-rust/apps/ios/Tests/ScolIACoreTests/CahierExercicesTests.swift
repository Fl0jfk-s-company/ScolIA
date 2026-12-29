import XCTest
@testable import ScolIACore

/// Exercices à correction automatique, côté élève (socle 20, C10) : miroir de `CahierExercicesTest.kt`.
final class CahierExercicesTests: XCTestCase {
    private let tentative = #"""
    {"id":"te1","travail_id":"t1","exercice_id":"e1","titre":"QCM","consigne":"","numero":1,"commencee_le":"2027-01-01T08:00:00Z",
     "terminee_le":null,"terminee_par":null,"fin_prevue_le":null,"secondes_restantes":65,"reprise":false,"score_propose":null,"bareme":3.5,
     "correction":"remise","corrections":[],
     "questions":[{"id":"q1","rang":1,"type":"choix_unique","enonce":"?","points":2.0,"choix":[{"id":"a","libelle":"A"},{"id":"b","libelle":"B"}],"propositions":[],"nb_trous":0}],
     "reponses":[{"question_id":"q1","elements":[{"rang":1,"choix_id":"a","valeur":null}]}]}
    """#

    func testPassationReponseEtRemise() async throws {
        let s = FauxServeur([
            "GET /cahier/c10/travaux/t1/passation": (200, #"""
            [{"exercice_id":"e1","ordre":1,"titre":"QCM","consigne":"","nb_questions":1,"bareme":3.5,"tentatives_max":2,"tentatives_faites":1,
              "duree_accordee_min":null,"correction":"remise","tentative_ouverte_id":null,"dernier_score":1.0,"peut_commencer":true}]
            """#),
            "POST /cahier/c10/travaux/t1/exercices/e1/tentatives": (200, tentative),
            "PUT /cahier/c10/tentatives/te1/reponses/q1": (200, #"{"question_id":"q1","enregistree_le":"2027-01-01T08:00:01Z","correction":null}"#),
            "POST /cahier/c10/tentatives/te1/terminer": (200, tentative),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let liste = try await c.exercicesDuTravail("t1")
        XCTAssertEqual(liste.first.flatMap(ExercicesRegles.action), "Recommencer")
        let t = try await c.commencerExercice("t1", "e1", appareil: "app-1")
        XCTAssertEqual(ExercicesRegles.choixRetenus(t.reponses.first?.elements ?? []), ["a"])
        _ = try await c.repondreExercice("te1", "q1", appareil: "app-1", ExercicesRegles.elementsTexte("  douze "))
        let envoye = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(envoye.contains(#""valeur":"douze""#) && envoye.contains(#""appareil":"app-1""#), envoye)
        let fin = try await c.terminerExercice("te1", appareil: "app-1")
        XCTAssertEqual(fin.id, "te1")
    }

    func testReglesDeSaisie() {
        XCTAssertEqual(ExercicesRegles.nombre(3.5), "3,5")
        XCTAssertEqual(ExercicesRegles.minuteur(65), "1:05")
        XCTAssertNil(ExercicesRegles.elementsOrdre(["a": 1, "b": 1]))
        XCTAssertEqual(ExercicesRegles.elementsOrdre(["a": 2, "b": 1])?.compactMap(\.choixId), ["b", "a"])
        XCTAssertEqual(ExercicesRegles.elementsTrous(["", "x"]).map(\.rang), [2])
    }
}
