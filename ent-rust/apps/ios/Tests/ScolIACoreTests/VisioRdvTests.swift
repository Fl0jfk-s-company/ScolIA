import XCTest
@testable import ScolIACore

/// Visioconférence d'un rendez-vous (socle 33, VI1c), miroir de `VisioRdvTest.kt`.
final class VisioRdvTests: XCTestCase {
    func creneau(_ etat: String = "reserve_par_moi", enVisio: Bool = true) -> CreneauVu {
        CreneauVu(id: "c1", debut: "2026-12-21T17:00:00Z", fin: "2026-12-21T17:15:00Z", etat: etat, enVisio: enVisio)
    }

    func instant(_ s: String) -> Date { ISO8601DateFormatter().date(from: s)! }

    func testBoutonProposePourUnCreneauEnVisioEtPasPourUnCreneauSurPlace() {
        let pendant = instant("2026-12-21T17:05:00Z")
        XCTAssertTrue(VisioRdv.rejoignable(creneau(), maintenant: pendant))
        XCTAssertFalse(VisioRdv.rejoignable(creneau(enVisio: false), maintenant: pendant))
    }

    func testBoutonRejoindreDansLaFenetreDeMonRendezVous() {
        XCTAssertFalse(VisioRdv.rejoignable(creneau(), maintenant: instant("2026-12-21T16:49:59Z"), salleOuvrable: true))
        XCTAssertTrue(VisioRdv.rejoignable(creneau(), maintenant: instant("2026-12-21T16:50:00Z"), salleOuvrable: true))
        XCTAssertTrue(VisioRdv.rejoignable(creneau(), maintenant: instant("2026-12-21T17:10:00Z"), salleOuvrable: true))
        XCTAssertTrue(VisioRdv.rejoignable(creneau(), maintenant: instant("2026-12-21T17:29:59Z"), salleOuvrable: true))
        XCTAssertFalse(VisioRdv.rejoignable(creneau(), maintenant: instant("2026-12-21T17:30:00Z"), salleOuvrable: true))
        XCTAssertFalse(VisioRdv.rejoignable(creneau("libre"), maintenant: instant("2026-12-21T17:05:00Z"), salleOuvrable: true))
        XCTAssertFalse(VisioRdv.rejoignable(creneau("reserve_pour_cet_enfant"), maintenant: instant("2026-12-21T17:05:00Z"), salleOuvrable: true))
        XCTAssertFalse(VisioRdv.rejoignable(CreneauVu(id: "c1", debut: "illisible", fin: "2026-12-21T17:15:00Z", etat: "reserve_par_moi"), maintenant: instant("2026-12-21T17:05:00Z"), salleOuvrable: true))
    }

    func testAdresseChiffreeObligatoire() {
        XCTAssertTrue(VisioRdv.adresseAcceptable("wss://visio.scolia.fr"))
        XCTAssertFalse(VisioRdv.adresseAcceptable("ws://visio.scolia.fr"))
        XCTAssertFalse(VisioRdv.adresseAcceptable("https://visio.scolia.fr"))
        XCTAssertFalse(VisioRdv.adresseAcceptable("wss://"))
        XCTAssertFalse(VisioRdv.adresseAcceptable(nil))
    }

    func testIssueSelonLaReponseDuServeur() {
        XCTAssertEqual(VisioRdv.issue(EntreeVisio(etat: "attente")), .enAttente)
        XCTAssertEqual(VisioRdv.issue(EntreeVisio(etat: "admis", url: "wss://v.fr", salle: "s", jeton: "jt")), .entree(url: "wss://v.fr", jeton: "jt"))
        XCTAssertEqual(VisioRdv.issue(EntreeVisio(etat: "admis", url: "ws://v.fr", salle: "s", jeton: "jt")), .refus(VisioRdv.messageAdresseRefusee))
        XCTAssertEqual(VisioRdv.issue(EntreeVisio(etat: "admis", url: "wss://v.fr", salle: "s", jeton: "")), .refus(VisioRdv.messageIndisponible))
        XCTAssertEqual(VisioRdv.issue(EntreeVisio(etat: "autre")), .refus(VisioRdv.messageIndisponible))
        XCTAssertEqual(EntreeVisio(etat: "admis", url: "wss://v.fr", salle: "s", jeton: "secret").description, "EntreeVisio(admis)")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("visio_rdv", cas: [
            "attente": { _ = try await $0.rejoindreVisio("00000000-0000-0000-0000-000000000001") },
            "admis": { _ = try await $0.rejoindreVisio("00000000-0000-0000-0000-000000000001") },
        ])
    }
}
