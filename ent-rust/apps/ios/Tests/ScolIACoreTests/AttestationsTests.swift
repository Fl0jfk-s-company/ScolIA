import XCTest
@testable import ScolIACore

/// Attestations de paiement de la famille (socle 25, P10), miroir de `AttestationsTest.kt`.
final class AttestationsTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.attestations))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.attestations))
    }

    func testDecodeEtLibelles() async throws {
        let s = FauxServeur([
            "GET /paiements/mes-attestations": (200, #"[{"id":"a1","numero":"A000007","type_attestation":"paiement","periode_debut":"2026-09-01","periode_fin":"2026-12-31","total_centimes":30000,"delivre_le":"2026-12-18T10:00:00Z","champ_futur":1,"lignes":[{"rang":1,"eleve_libelle":"Léa","categorie":"cantine","montant_centimes":30000}],"conforme":true},{"id":"a0","numero":"A000003","type_attestation":"frais_garde","delivre_le":"2026-07-01T10:00:00Z","conforme":false}]"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let l = try await c.mesAttestations()
        XCTAssertEqual(l.count, 2)
        let a = Attestations.ordonnees(l)[0]
        XCTAssertEqual(a.numero, "A000007")
        XCTAssertEqual(Attestations.titre(a), "Attestation de paiement A000007 · 300,00\u{00A0}€")
        XCTAssertEqual(Attestations.periode(a), "Du 01/09/2026 au 31/12/2026")
        XCTAssertEqual(Attestations.libelleLigne(a.lignes[0]), "Léa · Cantine : 300,00\u{00A0}€")
        XCTAssertNil(Attestations.alerteConformite(a))
        XCTAssertNotNil(Attestations.alerteConformite(l[1]))
    }
}
