import XCTest
@testable import ScolIACore

/// Noter un fait (discipline, socle 13, D1) : miroir d'`NoterFaitTest.kt`.
final class NoterFaitTests: XCTestCase {
    func testTexteVideOuTropLongRefuse() {
        XCTAssertNotNil(NoterFait.erreurTexte("   "))
        XCTAssertNil(NoterFait.erreurTexte(String(repeating: "a", count: 300)))
        XCTAssertNotNil(NoterFait.erreurTexte(String(repeating: "a", count: 301)))
        XCTAssertNil(NoterFait.erreurTexte(String(repeating: "é", count: 300)))
    }

    func testCorpsBorneEtVisibiliteOptionnelle() throws {
        let c = try XCTUnwrap(NoterFait.corps(eleveId: "e1", sens: .negative, categorieId: nil, texte: "  Bavarde  ", visibleFamille: nil))
        XCTAssertEqual(c.eleves, ["e1"])
        XCTAssertEqual(c.sens, "negative")
        XCTAssertEqual(c.texte, "Bavarde")
        XCTAssertNil(c.visibleFamille)
        XCTAssertNil(NoterFait.corps(eleveId: "e1", sens: .positive, categorieId: nil, texte: "", visibleFamille: true))
    }

    func testCategoriesActivesDansLOrdre() {
        let l = NoterFait.categories([
            CategorieFait(id: "b", codeScolia: "x", libelle: "Bavardage", actif: true, ordre: 2),
            CategorieFait(id: "a", codeScolia: "y", libelle: "Aide", actif: true, ordre: 1),
            CategorieFait(id: "c", codeScolia: "z", libelle: "Ancienne", actif: false, ordre: 0),
        ])
        XCTAssertEqual(l.map(\.id), ["a", "b"])
    }

    func testConfirmationDitCeQuiEstVu() {
        XCTAssertTrue(NoterFait.confirmation(sens: .positive, visibleFamille: true, nom: "Léa").contains("La famille le verra."))
        XCTAssertTrue(NoterFait.confirmation(sens: .negative, visibleFamille: nil, nom: "Léa").contains("ne le verra pas"))
    }

    func testDroitObserverAfficheLeBouton() {
        let me = Me(userId: "u", email: "x", etablissementId: "e", role: "prof", eleveId: nil, passkeyCount: 1, portee: "complete")
        XCTAssertTrue(Capacites.espace(me: me, droits: [Droit(action: "discipline.observer", portee: "mes_classes")]).observe)
        XCTAssertFalse(Capacites.espace(me: me, droits: []).observe)
    }

    func testCorpsEncodeEnSnakeCaseSansVisibiliteAbsente() throws {
        let d = try ApiClient.encodeur.encode(ObservationBody(eleves: ["e1"], sens: "positive", categorieId: "c1", texte: "Bravo"))
        let j = try XCTUnwrap(String(data: d, encoding: .utf8))
        XCTAssertTrue(j.contains("\"categorie_id\""))
        XCTAssertFalse(j.contains("visible_famille"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("noter_fait", cas: [
            "categories": { _ = try await $0.categoriesDiscipline() },
            "observations": { _ = try await $0.noterFait(ObservationBody(eleves: ["e1"], sens: "positive", texte: "A aidé un camarade")) },
        ])
    }
}
