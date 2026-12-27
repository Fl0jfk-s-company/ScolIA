import XCTest
@testable import ScolIACore

/// « Internat : appel de nuit » (socle 41, I10) : miroir d'`InternatAppelTest.kt`.
final class InternatAppelTests: XCTestCase {
    func testNuitEnCoursDeMidiAMidi() {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        let d = cal.date(from: DateComponents(year: 2026, month: 9, day: 15, hour: 0, minute: 30))!
        XCTAssertEqual(InternatAppel.nuitEnCours(d, calendrier: cal), "2026-09-14")
    }

    func testJournalDernierGesteEtVue() throws {
        let j = JournalAppelNuit()
        j.noter(PointageEnAttente(appel: "a1", eleve: "e1", marque: "present", a: "2026-09-14T20:00:00Z"))
        j.noter(PointageEnAttente(appel: "a1", eleve: "e1", marque: "absent", a: "2026-09-14T20:01:00Z"))
        XCTAssertEqual(j.enAttente().count, 1)
        let copie = JournalAppelNuit()
        try copie.importer(try j.exporter())
        XCTAssertEqual(copie.enAttente(), j.enAttente())
        let appel = AppelNuit(id: "a1", nuit: "2026-09-14", typeAppel: "soir", perimetre: "internat", etat: "ouvert", nbAttendus: 2, complement: 0)
        let v = InternatAppel.appliquer(
            VueAppelNuit(appel: appel, lignes: [LigneAppelNuit(eleveId: "e2"), LigneAppelNuit(eleveId: "e1", chambreCode: "A1")]),
            j.enAttente()
        )
        XCTAssertEqual(v.nbPointes, 1)
        XCTAssertEqual(InternatAppel.ordonner(v.lignes).map(\.eleveId), ["e1", "e2"])
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("internat_appel", cas: [
            "appels": { _ = try await $0.appelsNuit("2026-09-14") },
            "vue": { _ = try await $0.vueAppelNuit("a1") },
            "ouvrir": { _ = try await $0.ouvrirAppelNuit(OuvertureAppelNuit(nuit: "2026-09-14", typeAppel: "soir")) },
            "pointer": { try await $0.pointerNuit("a1", PointageNuit(eleveId: "e1", marque: "present", a: "2026-09-14T20:00:00Z")) },
            "cloture": { _ = try await $0.cloturerAppelNuit("a1") },
            "validation": { _ = try await $0.validerAppelNuit("a1") },
        ])
    }
}
