import XCTest
@testable import ScolIACore

/// « Mes congés et mon contrat » (socle 49, RH-M1) : miroir de `PaieCompteursTest.kt`.
final class PaieCompteursTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testSoldesEtContratsSontDecodesEtFormates() async throws {
        let s = FauxServeur([
            "GET /rh/compteurs/moi": (200, #"[{"code":"CP","libelle":"Congés payés","unite":"jours","solde_milli":12500},{"code":"RTT","libelle":"Modulation","unite":"heures","solde_milli":-1000}]"#),
            "GET /rh/mes-contrats": (200, #"[{"id":"c1","salarie_id":"s","type_contrat":"cdi","du":"2020-09-01","au":null,"quotite_bps":8000,"quotite_effective_bps":8000,"etat":"en_cours","avenants":[]},{"id":"c0","type_contrat":"cdd","du":"2019-09-01","au":"2020-06-30","etat":"annule"}]"#),
        ])
        let c = client(s)
        let soldes = try await c.paieMesSoldes()
        XCTAssertEqual(PaieCompteurs.solde(soldes[0]), "12,5 jours")
        XCTAssertEqual(PaieCompteurs.solde(soldes[1]), "-1 heure")
        XCTAssertEqual(PaieCompteurs.solde(MonSolde(code: "X", libelle: "x", unite: "jours", soldeMilli: 1000)), "1 jour")
        XCTAssertEqual(PaieCompteurs.solde(MonSolde(code: "X", libelle: "x", unite: "jours", soldeMilli: 0)), "0 jour")
        XCTAssertEqual(PaieCompteurs.solde(MonSolde(code: "X", libelle: "x", unite: "jours", soldeMilli: 250)), "0,25 jour")
        let contrats = PaieCompteurs.visibles(try await c.paieMesContrats())
        XCTAssertEqual(contrats.map(\.id), ["c1"])
        XCTAssertEqual(PaieCompteurs.periode(contrats[0]), "Du 01/09/2020, sans date de fin · 80 %")
        XCTAssertEqual(PaieCompteurs.libelleType("cdi"), "CDI")
        XCTAssertEqual(PaieCompteurs.libelleEtat("en_cours"), "En cours")
        XCTAssertEqual(PaieCompteurs.quotite(8750), "87,5 %")
    }

    func testLeModuleEstPourLePersonnel() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: []).contient(.paieCompteurs))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.paieCompteurs))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.paieCompteurs))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("paie_compteurs", cas: [
            "soldes": { _ = try await $0.paieMesSoldes() },
            "contrats": { _ = try await $0.paieMesContrats() },
        ])
    }
}
