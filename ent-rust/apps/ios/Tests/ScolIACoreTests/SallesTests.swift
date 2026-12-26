import XCTest
@testable import ScolIACore

/// Réservation de salles : forme de la saisie, série, déplacement et compte rendu.
final class SallesTests: XCTestCase {
    private var saisie: SaisieSalle {
        SaisieSalle(salleId: "s1", jour: "2026-12-07", intitule: " Atelier ", semaines: 2, jusquau: "2026-12-21")
    }

    func testSaisieEtSerie() {
        XCTAssertNil(SallesMobile.erreur(saisie))
        let d = SallesMobile.demande(saisie)
        XCTAssertEqual(d.serie, SerieSalle(joursSemaine: [1], intervalleSemaines: 2, au: "2026-12-21"))
        XCTAssertEqual(d.intitule, "Atelier")
        var fausse = saisie
        fausse.fin = "13:00"
        XCTAssertNotNil(SallesMobile.erreur(fausse))
        XCTAssertNil(SallesMobile.deplacement(saisie, serie: true).jour)
        XCTAssertEqual(SallesMobile.deplacement(saisie, serie: false).jour, "2026-12-07")
    }

    func testSerieEnConflit() {
        let r = RapportSalle(ecrit: false, occurrences: [OccurrenceSalle(jour: "2026-12-07", conflit: nil),
                                                         OccurrenceSalle(jour: "2026-12-14", conflit: "déjà réservée")])
        XCTAssertEqual(SallesMobile.datesLibres(r), 1)
        XCTAssertEqual(SallesMobile.resume(r), "Rien n'est réservé : 14/12 : déjà réservée")
    }
}
