import XCTest
@testable import ScolIACore

final class DiffusionsTests: XCTestCase {
    private func d(_ id: String, _ recue: String, lu: String? = nil) -> DiffusionRecue {
        DiffusionRecue(diffusionId: id, titre: "Titre \(id)", texte: "Texte", recueLe: recue, luLe: lu)
    }

    func testNonLusDAbordPuisLePlusRecent() {
        let l = [d("vieux", "2026-12-20T10:00:00Z", lu: "2026-12-20T11:00:00Z"), d("neuf-lu", "2026-12-26T10:00:00Z", lu: "2026-12-26T11:00:00Z"), d("neuf", "2026-12-25T10:00:00Z")]
        XCTAssertEqual(["neuf", "neuf-lu", "vieux"], Diffusions.trier(l).map(\.diffusionId))
        XCTAssertEqual(1, Diffusions.nonLus(l))
    }

    func testLeTitreDeSectionDitLesNonLus() {
        XCTAssertEqual("Messages de l'établissement", Diffusions.titreSection([]))
        XCTAssertEqual("Messages de l'établissement (1 non lu)", Diffusions.titreSection([d("a", "x")]))
        XCTAssertEqual("Messages de l'établissement (2 non lus)", Diffusions.titreSection([d("a", "x"), d("b", "y")]))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("diffusions", cas: [
            "recues": { _ = try await $0.diffusionsRecues() },
        ])
    }
}
