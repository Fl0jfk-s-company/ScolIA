import XCTest
@testable import ScolIACore

/// Compétences d'une évaluation (socle 22, C2), miroir de `CompetencesEvaluationContratTest.kt`.
final class CompetencesEvaluationContratTests: XCTestCase {
    func testUnNonEvaluableEnregistreNAffichePasUnMotifInvente() throws {
        let json = Data(#"{"element_id":"e1","echelle_code":"maitrise","statut":"non_evaluable"}"#.utf8)
        let v = CompetencesEvaluation.valeur(try ApiClient.decodeur.decode(CaseCompetence.self, from: json))
        XCTAssertEqual(CompetencesEvaluation.options(nil, actuelle: v).first { $0.valeur == v }?.libelle, "Non évaluable")
        XCTAssertNil(CompetencesEvaluation.options(nil, actuelle: "ne").first { $0.valeur == v })
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("competences_evaluation", cas: [
            "grille": { _ = try await $0.competencesEvaluation("ev") },
            "saisie": { _ = try await $0.saisirCompetencesEvaluation("ev", SaisirColonnesBody(saisies: [])) },
        ])
    }
}
