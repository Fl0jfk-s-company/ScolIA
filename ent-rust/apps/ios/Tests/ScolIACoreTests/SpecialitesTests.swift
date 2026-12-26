import XCTest
@testable import ScolIACore

/// Spécialités : contrat `contrat/mobile/specialites/` et règles d'affichage (miroir de `SpecialitesTest.kt`).
final class SpecialitesTests: XCTestCase {
    func testContrat() async throws {
        try await ContratModule.verifier("specialites", cas: [
            "ecran": { _ = try await $0.specialites() },
            "choisir": { try await $0.choisirSpecialite("e", creneau: "s", cle: "k") },
            "retirer": { try await $0.retirerSpecialite("e", creneau: "s", cle: "k") },
            "valider": { try await $0.validerSpecialites("camp", eleve: "e", valider: true, cle: "k") },
        ])
    }

    func testReglesDAffichage() {
        let complet = CreneauSpecialite(id: "s1", specialite: "NSI", jour: "2027-01-25", debut: "09:00", fin: "10:00", places: 2, pris: 2)
        let libre = CreneauSpecialite(id: "s2", specialite: "NSI", jour: "2027-01-25", debut: "09:00", fin: "10:00", places: 2, pris: 0)
        let c = CampagneSpecialites(id: "c", titre: "t", minChoix: 1, maxChoix: 2, ouverte: true, creneaux: [complet, libre])
        let e = EleveSpecialites(eleveId: "e", nom: "n", classe: "2A")
        XCTAssertEqual(Specialites.libelle(complet), "NSI, 25/01 de 09:00 à 10:00")
        XCTAssertEqual(Specialites.places(complet), "complet")
        XCTAssertEqual(Specialites.proposables(c, e), [libre])
        XCTAssertFalse(Specialites.validable(c, e))
        XCTAssertTrue(Specialites.validable(c, EleveSpecialites(eleveId: "e", nom: "n", classe: "2A", choisis: ["s2"])))
        XCTAssertTrue(RegistreModules.declarations.contains { $0.module == .specialites })
    }
}
