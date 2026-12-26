import XCTest
@testable import ScolIACore

/// Famille, procurations temporaires (socle 4, A5), miroir de `ProcurationsTest.kt`.
final class ProcurationsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    private var saisie: SaisieProcuration {
        var s = SaisieProcuration()
        s.prenom = "Ana"; s.nom = "Roy"; s.relation = "tante"; s.du = "01/03/2027"; s.au = "01/06/2027"; s.droits = ["remise"]
        return s
    }

    func testSaisieBorneeATroisMois() {
        let jour = "2027-03-01"
        XCTAssertEqual(Procurations.corps(eleveId: "e", saisie, aujourdhui: jour)?.au, "2027-06-01")
        var trop = saisie; trop.au = "02/06/2027"
        XCTAssertNil(Procurations.corps(eleveId: "e", trop, aujourdhui: jour))
        var passe = saisie; passe.du = "28/02/2027"
        XCTAssertNil(Procurations.corps(eleveId: "e", passe, aujourdhui: jour))
        var sansDroit = saisie; sansDroit.droits = []
        XCTAssertNil(Procurations.corps(eleveId: "e", sansDroit, aujourdhui: jour))
        XCTAssertFalse(Procurations.droitsProposables(peutAutoriserSorties: false).contains("remise"))
    }

    func testRelireDemanderRevoquer() async throws {
        let liste = #"[{"id":"p1","eleve_id":"e","eleve_nom":"Léa Roy","nom":"Roy","prenom":"Ana","telephone":null,"relation":"tante","du":"2027-03-01","au":"2027-04-01","droits":["remise"],"statut":"active","refus_motif":null,"cree_le":"2027-03-01T08:00:00Z","interdiction":false,"fiches_proches":[]}]"#
        let s = FauxServeur([
            "GET /famille/procurations": (200, liste),
            "POST /famille/procurations": (201, ""),
            "POST /famille/procurations/p1/revoquer": (204, ""),
        ])
        let lues = try await client(s).mesProcurations()
        XCTAssertTrue(Procurations.revocable(lues[0]))
        let corps = try XCTUnwrap(Procurations.corps(eleveId: "e", saisie, aujourdhui: "2027-03-01"))
        try await client(s).demanderProcuration(corps, cle: "k1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k1")
        try await client(s).revoquerProcuration("p1")
        XCTAssertEqual(s.recues.last?.methode, "POST")
    }
}
