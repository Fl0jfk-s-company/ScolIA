import XCTest
@testable import ScolIACore

/// Mon colloscope, côté étudiant de CPGE (socle 51, PBA4 mobile), et navigation par jour du colleur : miroir de `MonColloscopeTest.kt`.
final class MonColloscopeTests: XCTestCase {
    static let dossier: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d).appendingPathComponent("cpge")
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile/cpge")
    }()

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.dossier.appendingPathComponent("\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func instant(_ iso: String) -> Date { ColleCpge.instant(iso)! }

    func testModulePourLEtudiantSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.monColloscope))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.monColloscope))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cpge.colles", portee: "etablissement")]).contient(.monColloscope))
    }

    func testLaFixtureSeDecodeEtSePresente() async throws {
        let s = FauxServeur(["GET /postbac/cpge/mon-colloscope": (200, try fixture("mon_colloscope"))])
        let r = try await client(s).monColloscope()
        XCTAssertEqual(r.colles.count, 3)
        XCTAssertEqual(MonColloscope.trinome(r), "Trinôme 4 avec Durand Zoé, Roy Ana")
        XCTAssertEqual(MonColloscope.libelleCredits(r.credits), "Crédits : 60 sur 60")
        let jours = MonColloscope.parJour(r.colles)
        XCTAssertEqual(jours.map(\.jour), ["2027-03-10", "2027-03-17"])
        XCTAssertEqual(jours[0].libelle, "Mercredi 10 mars")
        XCTAssertEqual(jours[0].colles.map(\.id), ["c1", "c2"])
        let faite = r.colles.first { $0.id == "c1" }!
        XCTAssertEqual(MonColloscope.titre(faite), "Mathématiques · 16:00")
        XCTAssertEqual(MonColloscope.detail(faite), "1 h · avec Martin Claire · salle B12")
        XCTAssertEqual(MonColloscope.libelleNote(faite), "14,5/20")
        let reportee = r.colles.first { $0.id == "c2" }!
        XCTAssertEqual(MonColloscope.libelleEtat(reportee.etat), "Reportée")
        XCTAssertEqual(MonColloscope.motif(reportee), "Colleur malade")
        XCTAssertEqual(MonColloscope.libelleNote(reportee), "")
        XCTAssertEqual(MonColloscope.detail(reportee), "45 min")
        XCTAssertNil(MonColloscope.motif(faite))
    }

    func testProchaineColleEstLaPremierePrevueAVenir() async throws {
        let s = FauxServeur(["GET /postbac/cpge/mon-colloscope": (200, try fixture("mon_colloscope"))])
        let r = try await client(s).monColloscope()
        XCTAssertEqual(MonColloscope.prochaine(r.colles, maintenant: instant("2027-03-11T08:00:00Z"))?.id, "c3")
        XCTAssertNil(MonColloscope.prochaine(r.colles, maintenant: instant("2027-03-18T08:00:00Z")))
    }

    func testAbsentNoteManquanteEtCreditsNonAttribues() {
        let base = MaColle(id: "c", trinomeNumero: 1, creneauDebut: "2027-03-10T15:00:00Z", dureeMinutes: 60, etat: "faite")
        XCTAssertEqual(MonColloscope.libelleNote(MaColle(id: "c", trinomeNumero: 1, creneauDebut: base.creneauDebut, dureeMinutes: 60, etat: "faite", absent: true)), "Absent")
        XCTAssertEqual(MonColloscope.libelleNote(base), "Pas encore notée")
        XCTAssertEqual(MonColloscope.libelleNote(MaColle(id: "c", trinomeNumero: 1, creneauDebut: base.creneauDebut, dureeMinutes: 60, etat: "prevue", note: 12)), "")
        XCTAssertEqual(MonColloscope.titre(base), "Colle · 16:00")
        XCTAssertEqual(MonColloscope.libelleCredits(nil), "Crédits : pas encore attribués")
        XCTAssertEqual(MonColloscope.trinome(MonColloscopeReponse()), "")
    }

    func testLaDateDeDepartEstTransmiseEtUnRefusRemonte() async throws {
        let s = FauxServeur(["GET /postbac/cpge/mon-colloscope?depuis=2027-01-01": (200, #"{"colles":[],"camarades":[],"credits":null}"#)])
        let r = try await client(s).monColloscope(depuis: "2027-01-01")
        XCTAssertTrue(r.colles.isEmpty)
        let refus = FauxServeur(["GET /postbac/cpge/mon-colloscope": (403, "interdit")])
        do { _ = try await client(refus).monColloscope(); XCTFail("un refus doit remonter") } catch { XCTAssertTrue(true) }
    }

    func testNavigationParJourDuColleur() async throws {
        XCTAssertEqual(ColleCpge.decaler("2027-03-10", 1), "2027-03-11")
        XCTAssertEqual(ColleCpge.decaler("2027-03-01", -1), "2027-02-28")
        XCTAssertEqual(ColleCpge.decaler("illisible", 1), "illisible")
        XCTAssertEqual(ColleCpge.aujourdhui(instant("2027-03-09T23:30:00Z")), "2027-03-10", "jour de Paris, pas UTC")
        XCTAssertEqual(ColleCpge.libelleJour("2027-03-10", aujourdhui: "2027-03-10"), "Aujourd'hui")
        XCTAssertEqual(ColleCpge.libelleJour("2027-03-09", aujourdhui: "2027-03-10"), "Hier")
        XCTAssertEqual(ColleCpge.libelleJour("2027-03-11", aujourdhui: "2027-03-10"), "Demain")
        XCTAssertEqual(ColleCpge.libelleJour("2027-03-12", aujourdhui: "2027-03-10"), "Vendredi 12 mars")
        let s = FauxServeur(["GET /postbac/cpge/colles?jour=2027-03-11": (200, "[]")])
        let l = try await client(s).mesCollesDuJour(jour: "2027-03-11")
        XCTAssertTrue(l.isEmpty)
    }
}
