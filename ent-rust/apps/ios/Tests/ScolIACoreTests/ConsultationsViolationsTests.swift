import XCTest
@testable import ScolIACore

/// « Qui a consulté le dossier » et la violation ouverte avec son horloge : logique pure.
final class ConsultationsViolationsTests: XCTestCase {
    func testPhrasesDesConsultations() {
        let l = LigneConsultation(le: "2026-11-03T09:05:00Z", fonction: "Enseignant", service: "Enseignement",
                                  nature: "Consultation", section: "Scolarité", motif: "Urgence")
        XCTAssertEqual(ConsultationsDossier.qui(l), "Enseignant · Enseignement")
        XCTAssertEqual(ConsultationsDossier.quoi(l), "Consultation · Scolarité — motif : Urgence")
        XCTAssertEqual(ConsultationsDossier.heure(l.le), "10:05")
        XCTAssertEqual(ConsultationsDossier.qui(LigneConsultation(le: "", mention: "Support")), "Support")
        XCTAssertEqual(ConsultationsDossier.synthese(1), "1 consultation sur la période.")
    }

    func testViolationsOuvertesEtHorloge() throws {
        let json = """
        [{"id":"a","reference":"VIO-1","intitule":"Clé","connue_le":"2027-01-10T08:00:00Z","echeance_cnil_le":"2027-01-13T08:00:00Z","heures_restantes":10},
         {"id":"b","reference":"VIO-2","intitule":"Close","connue_le":"2026-11-01T08:00:00Z","echeance_cnil_le":"2026-11-04T08:00:00Z","close_le":"2026-11-10T08:00:00Z"}]
        """
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let l = ViolationsOuvertes.ouvertes(try d.decode([ViolationOuverte].self, from: Data(json.utf8)))
        XCTAssertEqual(l.map(\.reference), ["VIO-1"])
        XCTAssertEqual(ViolationsOuvertes.horloge(l[0]), "Reste 10 h : notifier avant le 13/01 à 09:00")
        XCTAssertTrue(ViolationsOuvertes.urgent(l[0]))
    }
}
