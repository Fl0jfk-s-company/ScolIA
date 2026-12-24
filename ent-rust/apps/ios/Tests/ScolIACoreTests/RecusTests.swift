import XCTest
@testable import ScolIACore

/// Reçus et quittances de la famille (socle 25, P1d), miroir de `RecusTest.kt`.
final class RecusTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.recus))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.recus))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.recus))
    }

    func testDecodeEtOrdonne() async throws {
        let s = FauxServeur([
            "GET /paiements/mes-recus": (200, #"[{"id":"a","numero":"R000001","nature":"recu","montant_centimes":8000,"moyen":"cheque","date_effet":"2026-09-01","emis_le":"2026-09-01T08:00:00Z","champ_futur":1,"lignes":[{"rang":1,"facture_id":"f","facture_numero":"F1","montant_centimes":8000,"reste_apres_centimes":0}]},{"id":"b","numero":"Q000002","nature":"quittance","montant_centimes":8000,"emis_le":"2026-09-02T08:00:00Z","conforme":false}]"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let l = try await c.mesRecus()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(l[0].lignes[0].factureNumero, "F1")
        XCTAssertEqual(Recus.ordonnes(l).first?.id, "b")
        XCTAssertNotNil(Recus.alerteConformite(l[1]))
        XCTAssertNil(Recus.alerteConformite(l[0]))
    }

    func testFormats() {
        XCTAssertEqual(Recus.euros(123456), "1\u{202F}234,56\u{00A0}€")
        XCTAssertEqual(Recus.euros(-5), "-0,05\u{00A0}€")
        XCTAssertEqual(Recus.date("2026-09-01T10:00"), "01/09/2026")
        XCTAssertEqual(Recus.date("abc"), "abc")
        XCTAssertEqual(Recus.libelleNature("annulation"), "Pièce d'annulation")
    }
}
