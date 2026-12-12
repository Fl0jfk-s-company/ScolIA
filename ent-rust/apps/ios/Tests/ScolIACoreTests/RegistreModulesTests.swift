import XCTest
@testable import ScolIACore

/// Garde-fou du registre (miroir de `RegistreModulesTest.kt`).
final class RegistreModulesTests: XCTestCase {
    private var modules: [Module] { RegistreModules.declarations.map(\.module) }

    func testIdentifiantsEtOrdresUniques() {
        XCTAssertEqual(modules.count, Set(modules.map(\.id)).count, "identifiant de module en double")
        XCTAssertEqual(modules.count, Set(modules.map(\.ordre)).count, "ordre d'affichage en double")
    }

    func testAccueilEnTeteEtMonCompteEnQueue() {
        XCTAssertEqual(modules.min { $0.ordre < $1.ordre }, .accueil)
        XCTAssertEqual(modules.max { $0.ordre < $1.ordre }, .profil)
    }

    func testModuleSansRegleInvisibleParDefaut() {
        let d = DeclarationModule(Module(id: "test", titre: "Test", ordre: 5, symbole: "star")) { _ in false }
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .personnel, droits: [], enseigne: false, dejaVisibles: [])))
    }
}
