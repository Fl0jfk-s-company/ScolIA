import XCTest
@testable import ScolIACore

/// Séances à places (socle 19, AG6), miroir de `SeancesPlacesTest.kt`.
final class SeancesPlacesTests: XCTestCase {
    private func creneau(prises: Int = 0) -> CreneauSeance {
        CreneauSeance(id: "c1", jour: "2027-01-05", heureDebut: "17:00:00", heureFin: "18:00:00", lieu: nil,
                      capacite: 2, prises: prises, annule: false, motifAnnulation: nil, passe: false)
    }

    func testPlacesEtHoraire() {
        XCTAssertEqual(SeancesPlaces.places(creneau()), "2 places")
        XCTAssertEqual(SeancesPlaces.places(creneau(prises: 1)), "1 place")
        XCTAssertEqual(SeancesPlaces.places(creneau(prises: 3)), "Complet (liste d'attente)")
        XCTAssertTrue(SeancesPlaces.quand(creneau()).hasSuffix("17h00–18h00"))
    }
}
