import XCTest
@testable import ScolIACore

/// Compétences d'une évaluation (socle 22, C2), miroir de `CompetencesEvaluationContratTest.kt`.
final class CompetencesEvaluationContratTests: XCTestCase {
    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("competences_evaluation", cas: [
            "grille": { _ = try await $0.competencesEvaluation("ev") },
            "saisie": { _ = try await $0.saisirCompetencesEvaluation("ev", SaisirColonnesBody(saisies: [])) },
        ])
    }
}
