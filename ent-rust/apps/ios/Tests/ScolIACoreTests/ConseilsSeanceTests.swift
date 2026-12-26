import XCTest
@testable import ScolIACore

/// Conseil de classe (socle 23) : décodage des réponses de `conseils_s23.rs`, règles d'écran et corps d'arrêt.
final class ConseilsSeanceTests: XCTestCase {
    func testLaFicheSeDecodeEtDecideDesGestes() throws {
        let json = """
        {"conseil":{"id":"c1","classe":"6A","periode":"1er trimestre","debut":"2026-12-08T15:30:00Z",
        "debut_local":"08/12/2026 16:30","salle":null,"president":"B. L.","etat":"prepare"},
        "eleves":[{"eleve_id":"e1","nom":"Arnaud Alexis","moyenne_generale":8.01,"absences":1,"absences_non_justifiees":1,"retards":1}],
        "participants":[],"mentions":[],"peut_preparer":true,"preside":true,"secretaire_de_seance":false}
        """
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let f = try d.decode(FicheConseil.self, from: Data(json.utf8))
        XCTAssertEqual(ConseilsSeance.resumeEleve(f.eleves[0]), "Moyenne 8,01 · 1 demi-journée(s) d'absence · 1 retard(s)")
        XCTAssertTrue(ConseilsSeance.peutOuvrirSeance(f))
        XCTAssertTrue(ConseilsSeance.peutDeposerAvis(f))
        XCTAssertFalse(ConseilsSeance.peutArreter(f))
    }

    func testLArretGardeCeQueLeWebASaisiEtExigeLeMotifSeulementSIlEstDejaArrete() {
        let ancien = ExamenConseil(eleveId: "e1", etat: "arrete", appreciationConseil: "A", avisExamen: "favorable",
                                   propositionNature: "passage", propositionMotif: nil, mentionTypeIds: ["m1"])
        let c = ConseilsSeance.corpsArret("e1", appreciation: " Bien. ", mentions: ["m2"], ancien: ancien, motif: "Erreur de saisie")
        XCTAssertEqual(c.appreciationConseil, "Bien.")
        XCTAssertEqual(c.avisExamen, "favorable")
        XCTAssertEqual(c.propositionNature, "passage")
        XCTAssertEqual(c.motifModification, "Erreur de saisie")
        XCTAssertNil(ConseilsSeance.corpsArret("e1", appreciation: "", mentions: [], ancien: nil, motif: "x").motifModification)
    }

    func testVisibleDuPersonnelQuiPrepareDesConseilsSeulement() {
        func ctx(_ p: Profil) -> ContexteModule { ContexteModule(profil: p, droits: [], enseigne: false, dejaVisibles: []) }
        XCTAssertFalse(ConseilsSeance.declaration.visiblePour(ctx(.personnel)))
        XCTAssertFalse(ConseilsSeance.declaration.visiblePour(ctx(.famille)))
        XCTAssertTrue(RegistreModules.declarations.contains { $0.module == .conseilsSeance })
    }
}
