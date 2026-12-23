import XCTest
@testable import ScolIACore

/// Régie d'avances (socle 48, CG4b) : miroir de `RegieAvancesTest.kt`, sur les fixtures `contrat/mobile/regie_avances/`.
final class RegieAvancesTests: XCTestCase {
    private func fixture(_ nom: String) throws -> String {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("contrat/mobile/regie_avances/\(nom).json")
        return try String(contentsOf: url, encoding: .utf8)
    }

    private func objet(_ nom: String) throws -> String {
        try fixture(nom).trimmingCharacters(in: .whitespacesAndNewlines).dropFirst().dropLast().trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func testRegiesEtDepensesSeDecodent() async throws {
        let s = FauxServeur([
            "GET /comptabilite/regies": (200, try fixture("regies")),
            "GET /comptabilite/regies/depenses?regie_id=r%201": (200, try fixture("depenses")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let r = try await c.regiesAvances()
        XCTAssertEqual(RegieAvances.euros(r[0].especesAttenduesCentimes), "260,00 €")
        XCTAssertTrue(RegieAvances.alerte(r[0])!.contains("48 h"))
        let d = try await c.depensesRegie("r 1")
        XCTAssertEqual(RegieAvances.libelleEtat(d[0].etat), "Justificatif attendu")
        XCTAssertEqual(RegieAvances.detail(d[0]), "Papeterie — justificatif en retard")
        XCTAssertTrue(RegieAvances.justifiable(d[0]))
    }

    func testSaisieEtDepotDuJustificatif() async throws {
        let un = try objet("depenses")
        let s = FauxServeur([
            "POST /comptabilite/regies/r%201/depenses": (201, un),
            "POST /comptabilite/regies/depenses/d%201/justificatif": (200, un),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let photo = FichierRegie(nom: "ticket.jpg", mimeType: "image/jpeg", contenuBase64: Data([1, 2, 3]).base64EncodedString())
        _ = try await c.saisirDepenseRegie("r 1", SaisirDepenseRegie(dateDepense: "2026-12-14", montantCentimes: 1250, libelle: "Craies", fichier: photo), cle: "k1")
        _ = try await c.deposerJustificatifRegie("d 1", photo, cle: "k2")
        XCTAssertEqual(s.recues.count, 2)
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["montant_centimes"] as? Int, 1250)
        XCTAssertEqual((j0["fichier"] as? [String: Any])?["contenu_base64"] as? String, "AQID")
        let j1 = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: Any]
        XCTAssertNotNil(j1["fichier"] as? [String: Any])
    }

    func testMontantsEtControlesDeSaisie() {
        XCTAssertEqual(RegieAvances.centimes("12,5"), 1250)
        XCTAssertEqual(RegieAvances.centimes(" 12.50 € "), 1250)
        XCTAssertEqual(RegieAvances.centimes("12"), 1200)
        XCTAssertNil(RegieAvances.centimes("0"))
        XCTAssertNil(RegieAvances.centimes("12,345"))
        XCTAssertNil(RegieAvances.centimes("abc"))
        XCTAssertEqual(RegieAvances.euros(1205), "12,05 €")
        XCTAssertTrue(RegieAvances.depenseValide(montant: "4", objet: "Craies"))
        XCTAssertFalse(RegieAvances.depenseValide(montant: "4", objet: "  "))
        XCTAssertFalse(RegieAvances.depenseValide(montant: "", objet: "Craies"))
    }

    func testVisibleDuSeulRegisseur() {
        let regisseur = ContexteModule(profil: .personnel, droits: [Droit(action: "regie.depenser", portee: "etablissement")], enseigne: false, dejaVisibles: [])
        XCTAssertTrue(RegieAvances.declaration.visiblePour(regisseur))
        XCTAssertFalse(RegieAvances.declaration.visiblePour(ContexteModule(profil: .personnel, droits: [], enseigne: false, dejaVisibles: [])))
        XCTAssertFalse(RegieAvances.declaration.visiblePour(ContexteModule(profil: .famille, droits: [Droit(action: "regie.depenser", portee: "etablissement")], enseigne: false, dejaVisibles: [])))
        XCTAssertTrue(RegistreModules.declarations.contains { $0.module == .regieAvances })
        XCTAssertGreaterThanOrEqual(Module.regieAvances.ordre, 250)
    }
}
