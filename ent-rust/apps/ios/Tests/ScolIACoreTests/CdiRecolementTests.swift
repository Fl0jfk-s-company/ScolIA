import XCTest
@testable import ScolIACore

/// Récolement du CDI et ISBN au scanner (socle 45, BIB9) : miroir de `CdiRecolementTest.kt`.
final class CdiRecolementTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testCampagnesScanEtBilan() async throws {
        let campagne = #"{"id":"c1","libelle":"Juin","localisation_id":null,"ouvert_le":"2026-12-01","clos_le":null,"scannes":3}"#
        let s = FauxServeur([
            "GET /cdi/recolements": (200, "[\(campagne)," + #"{"id":"c0","libelle":"Ancienne","ouvert_le":"2025-06-01","clos_le":"2025-06-30","scannes":9}]"#),
            "POST /cdi/recolements/c1/scans": (200, campagne),
            "GET /cdi/recolements/c1/bilan": (200, #"""
            {"attendus":10,"scannes":3,"manquants_total":7,"manquants":[{"exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune"}],
             "en_pret_mais_presents":[],"mal_ranges":[],"inconnus":["ZZZ"]}
            """#),
        ])
        let c = client(s)
        let l = try await c.recolementsCdi()
        XCTAssertEqual(RecolementCdiRegles.ouvertes(l).map(\.id), ["c1"])
        let apres = try await c.scannerRecolementCdi("c1", "CDI1", cle: "k")
        XCTAssertEqual(apres.scannes, 3)
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"code_barres":"CDI1"}"#)
        let b = try await c.bilanRecolementCdi("c1")
        XCTAssertEqual(RecolementCdiRegles.resume(b), "3 scannés · 10 attendus · 7 manquants")
        XCTAssertEqual(b.inconnus, ["ZZZ"])
    }

    func testLeCodeScanneEstBorne() {
        XCTAssertEqual(RecolementCdiRegles.code(" CDI1 "), "CDI1")
        XCTAssertNil(RecolementCdiRegles.code(""))
        XCTAssertNil(RecolementCdiRegles.code("a b"))
        XCTAssertNil(RecolementCdiRegles.code(String(repeating: "x", count: 41)))
    }

    func testUnIsbnSeReconnaitASaCle() {
        XCTAssertEqual(ComptoirCdi.isbn13("978-2-07-036822-8"), "9782070368228")
        XCTAssertNil(ComptoirCdi.isbn13("9782070368229"))
        XCTAssertNil(ComptoirCdi.isbn13("1234567890128"))
        XCTAssertNil(ComptoirCdi.isbn13("CDI000012"))
    }

    func testLInventaireExigeLeDroitExemplaires() {
        let me = Me(userId: "u", email: "x", etablissementId: "e", role: "prof", eleveId: nil, passkeyCount: 1, portee: "complete")
        XCTAssertTrue(Capacites.espace(me: me, droits: [Droit(action: "cdi.exemplaires", portee: "etablissement")]).modules.contains(.cdiRecolement))
        XCTAssertFalse(Capacites.espace(me: me, droits: [Droit(action: "cdi.preter", portee: "etablissement")]).modules.contains(.cdiRecolement))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("cdi_recolement", cas: [
            "campagnes": { _ = try await $0.recolementsCdi() },
            "scan": { _ = try await $0.scannerRecolementCdi("c1", "CDI000001", cle: "k") },
            "bilan": { _ = try await $0.bilanRecolementCdi("c1") },
        ])
    }
}
