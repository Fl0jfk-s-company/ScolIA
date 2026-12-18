import XCTest
@testable import ScolIACore

/// Discipline D11, tranche 2 : file de traitement, miroir de `FileDisciplineTest.kt`.
final class FileDisciplineTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func l(_ id: String, _ gravite: String = "ordinaire", prise: String? = nil, etat: String = "declare") -> LigneFile {
        LigneFile(id: id, numero: "INC-\(id)", survenuLe: "2027-03-08T10:15:00Z", lieuType: "cour", gravite: gravite, etat: etat, prisEnChargePar: prise, eleves: 2, elevesSansSuite: 1)
    }

    func testModulePourQuiALeDroitDeTraiter() {
        XCTAssertTrue(Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "discipline.incidents.traiter", portee: "etablissement")]).contient(.fileDiscipline))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "discipline.observer", portee: "mes_classes")]).contient(.fileDiscipline))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.fileDiscipline))
    }

    func testUrgentesEtPriseEnCharge() async throws {
        let f = [l("1", "immediate"), l("2", "immediate", prise: "u", etat: "pris_en_charge"), l("3")]
        XCTAssertEqual(FileDiscipline.urgentes(f), 1)
        XCTAssertTrue(FileDiscipline.prenable(f[0]))
        XCTAssertFalse(FileDiscipline.prenable(f[1]))
        XCTAssertEqual(FileDiscipline.resume(f), "3 incident(s) ouvert(s), dont 1 de gravité immédiate à prendre en charge.")
        XCTAssertEqual(FileDiscipline.resume([]), "Aucun incident à traiter.")
        XCTAssertTrue(FileDiscipline.detail(f[0]).contains("à prendre en charge"))
        let s = FauxServeur(["POST /discipline/incidents/i1/prise-en-charge": (204, "")])
        try await client(s).prendreEnChargeIncident("i1", cle: "k2")
        XCTAssertEqual(s.recues.first?.entetes["Idempotency-Key"], "k2")
        XCTAssertEqual(String(data: s.recues.first?.corps ?? Data(), encoding: .utf8), "{}")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("file_discipline", cas: [
            "file": { _ = try await $0.fileDiscipline() },
        ])
    }
}
