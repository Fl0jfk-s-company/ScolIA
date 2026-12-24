import XCTest
@testable import ScolIACore

/// Fiches de dialogue : miroir de `FichesDialogueTest.kt`.
final class FichesDialogueTests: XCTestCase {
    func testSaisieExigeVoeuSansDoublonEtSignature() {
        XCTAssertFalse(FichesDialogue.saisieValide(["", ""], signature: "A"))
        XCTAssertFalse(FichesDialogue.saisieValide(["x", "x"], signature: "A"))
        XCTAssertFalse(FichesDialogue.saisieValide(["x"], signature: "  "))
        XCTAssertTrue(FichesDialogue.saisieValide(["x", "", "y"], signature: "Parent Test"))
    }

    func testQuestionsGeneralesEtPropresALaDestination() {
        let q = [
            QuestionDialogue(id: "1", destinationId: nil, nature: "texte", libelle: "Générale"),
            QuestionDialogue(id: "2", destinationId: "d1", nature: "option", libelle: "Propre"),
            QuestionDialogue(id: "3", destinationId: "d2", nature: "option", libelle: "Autre"),
        ]
        XCTAssertEqual(FichesDialogue.questionsPour(q, destination: "d1").map(\.id), ["1", "2"])
    }
}
