import XCTest
@testable import ScolIACore

/// « Mes bulletins » (socle 49, RH16), miroir de `PaieBulletinsTest.kt` : fixtures `contrat/mobile/paie_bulletins/`
/// (identiques à ce que sérialise `ent-types`, test `paie_rh16`), requêtes émises, liste blanche, textes et montants.
final class PaieBulletinsTests: XCTestCase {
    static let dossier: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d).appendingPathComponent("paie_bulletins")
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile/paie_bulletins")
    }()

    let id = "11111111-1111-4111-8111-111111111111"

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.dossier.appendingPathComponent("\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testListeDecodee() async throws {
        let s = FauxServeur(["GET /rh/moi/bulletins": (200, try fixture("liste"))])
        let l = try await client(s).paieMesBulletins()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieBulletins.titreListe(l[0]), "décembre 2026")
        XCTAssertEqual(PaieBulletins.detailListe(l[0]), "Brut 2 000,00 € · Net à payer 1 520,00 €")
        XCTAssertEqual(PaieBulletins.titreListe(l[1]), "novembre 2026")
    }

    func testDetailDecodeEtGroupe() async throws {
        let s = FauxServeur(["GET /rh/moi/bulletins/\(id)": (200, try fixture("detail"))])
        let b = try await client(s).paieMonBulletin(id)
        XCTAssertEqual(b.resume.id, id)
        XCTAssertEqual(PaieBulletins.euros(b.resume.netAPayerCentimes), "1 520,00 €")
        XCTAssertEqual(PaieBulletins.euros(b.pasCentimes), "80,00 €")
        let g = PaieBulletins.groupes(b)
        XCTAssertEqual(g.map(\.titre), ["Gains", "Cotisations salariales"])
        XCTAssertEqual(PaieBulletins.libelleRubrique(g[1].lignes[0].rubrique), "Retraite de base (plafonnée)")
        XCTAssertEqual(PaieBulletins.euros(g[1].lignes[0].montantSalCentimes), "-138,00 €")
        XCTAssertEqual(PaieBulletins.taux(try XCTUnwrap(g[1].lignes[0].tauxSalPm)), "6,9 %")
        XCTAssertEqual(PaieBulletins.taux(b.pasTauxPm), "5 %")
        XCTAssertFalse(try fixture("detail").contains("empreinte"))
    }

    func testChaqueRequeteEstDansLaListeBlanche() async throws {
        let s = FauxServeur([
            "GET /rh/moi/bulletins": (200, try fixture("liste")),
            "GET /rh/moi/bulletins/\(id)": (200, try fixture("detail")),
        ])
        let c = client(s)
        _ = try await c.paieMesBulletins()
        _ = try await c.paieMonBulletin(id)
        let texte = try String(contentsOf: Self.dossier.appendingPathComponent("routes.txt"), encoding: .utf8)
        let gabarits = texte.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        XCTAssertEqual(s.recues.count, 2)
        for r in s.recues {
            let chemin = String(r.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count)).components(separatedBy: "?")[0]
            let ligne = "\(r.methode) \(chemin)"
            let ok = gabarits.contains { g in
                let p = g.split(separator: " ", maxSplits: 1).map(String.init)
                guard p.count == 2, p[0] == r.methode else { return false }
                let a = p[1].split(separator: "/", omittingEmptySubsequences: false)
                let b = chemin.split(separator: "/", omittingEmptySubsequences: false)
                return a.count == b.count && zip(a, b).allSatisfy { x, y in (x.hasPrefix("{") && x.hasSuffix("}")) || x == y }
            }
            XCTAssertTrue(ok, "\(ligne) hors de contrat/mobile/paie_bulletins/routes.txt")
            XCTAssertEqual(r.methode, "GET", "lecture seule")
        }
    }

    func testPdfDuBulletinOctetsBrutsEtListeBlanche() async throws {
        let s = FauxServeur(["GET /rh/moi/bulletins/\(id)/pdf": (200, "%PDF-1.4 test")])
        let octets = try await client(s).paieMonBulletinPdf(id)
        XCTAssertEqual(String(decoding: octets, as: UTF8.self), "%PDF-1.4 test")
        let texte = try String(contentsOf: Self.dossier.appendingPathComponent("routes.txt"), encoding: .utf8)
        XCTAssertTrue(texte.contains("GET /rh/moi/bulletins/{id}/pdf"))
    }

    func testMontantsLimites() {
        XCTAssertEqual(PaieBulletins.euros(0), "0,00 €")
        XCTAssertEqual(PaieBulletins.euros(5), "0,05 €")
        XCTAssertEqual(PaieBulletins.euros(123_456_789), "1 234 567,89 €")
        XCTAssertEqual(PaieBulletins.euros(-1), "-0,01 €")
        XCTAssertEqual(PaieBulletins.taux(0), "0 %")
        XCTAssertEqual(PaieBulletins.taux(2_400), "0,24 %")
        XCTAssertEqual(PaieBulletins.periode(annee: 2026, mois: 13), "13/2026")
        XCTAssertEqual(PaieBulletins.libelleRubrique("prime_exceptionnelle"), "Prime exceptionnelle")
        XCTAssertEqual(PaieBulletins.libelleNature("inconnue"), "Autres")
    }
}
