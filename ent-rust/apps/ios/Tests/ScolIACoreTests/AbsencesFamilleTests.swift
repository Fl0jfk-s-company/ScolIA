import XCTest
@testable import ScolIACore

final class AbsencesFamilleTests: XCTestCase {
    func testDernierJourVideVautUnSeulJour() {
        let c = AbsencesFamille.corps(eleveId: "e1", debutJour: "2026-03-02", finJour: "", motif: "maladie", commentaire: "  ")
        XCTAssertEqual(c?.finJour, "2026-03-02")
        XCTAssertNil(c?.commentaire)
    }

    func testSaisieIncoherenteRefusee() {
        XCTAssertEqual(AbsencesFamille.erreur(debutJour: "2026-03-02", finJour: "", motif: "", commentaire: ""), "Choisissez un motif.")
        XCTAssertNil(AbsencesFamille.corps(eleveId: "e1", debutJour: "2026-03-02", finJour: "2026-03-01", motif: "maladie", commentaire: ""))
    }

    func testSeulsLesEpisodesAJustifierRecoiventUnePiece() {
        let l = [EpisodeFamille(id: "a", jourDebut: "2026-03-02", jourFin: "2026-03-02", aJustifier: true),
                 EpisodeFamille(id: "b", jourDebut: "2026-03-03", jourFin: "2026-03-03", aJustifier: false)]
        XCTAssertEqual(AbsencesFamille.aCompleter(l).map(\.id), ["a"])
    }
}
