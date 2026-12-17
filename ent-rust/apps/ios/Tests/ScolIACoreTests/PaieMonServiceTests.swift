import XCTest
@testable import ScolIACore

/// « Mon service » (socle 49, RH-M1), miroir de `PaieMonServiceTest.kt` : fixtures `contrat/mobile/paie_mon_service/`
/// (identiques à ce que sérialise `ent-types`, test `mon_service_mobile`), requêtes émises, liste blanche, textes.
final class PaieMonServiceTests: XCTestCase {
    static let racine: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d)
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile")
    }()

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.racine.appendingPathComponent("paie_mon_service/\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let etat = "88888888-8888-8888-8888-888888888888"
    let ligne = "99999999-9999-9999-9999-999999999999"

    func testCompteursDecodesEtPhrases() async throws {
        let s = FauxServeur(["GET /rh/compteurs/moi": (200, try fixture("soldes"))])
        let l = try await client(s).paieMesCompteurs()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieMonService.phraseSolde(l[0]), "12,5 jours")
        XCTAssertEqual(PaieMonService.phraseSolde(l[1]), "-3,25 heures")
        XCTAssertEqual(PaieMonService.phraseSolde(MonSolde(code: "cp", libelle: "CP", unite: "jours", soldeMilli: 1000)), "1 jour")
        XCTAssertEqual(PaieMonService.phraseSolde(MonSolde(code: "cp", libelle: "CP", unite: "jours", soldeMilli: 0)), "0 jours")
    }

    func testEngagementsDecodesSansMontant() async throws {
        let s = FauxServeur(["GET /rh/moi/engagements": (200, try fixture("engagements"))])
        let l = try await client(s).paieMesEngagements()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieMonService.libelleNature(l[0].natureEngagement), "Assistant d'éducation")
        XCTAssertEqual(PaieMonService.phraseEngagement(l[0]),
                       "Contractuel de droit public · payé par l'EPLE mutualisateur · ScolIA suit et transmet un état à l'employeur payeur")
        XCTAssertEqual(PaieMonService.phraseEngagement(l[1]), PaieMonService.regimeNonFixe)
        XCTAssertEqual(PaieMonService.phrasePeriode(l[0]), "depuis le 1 septembre 2026")
        XCTAssertEqual(PaieMonService.phrasePeriode(l[1]), "du 1 septembre 2026 au 31 août 2027")
        let brut = try fixture("engagements")
        XCTAssertFalse(brut.contains("montant") || brut.contains("centimes"))
    }

    func testEtatDeServiceDecodeEtPhrase() async throws {
        let s = FauxServeur(["GET /rh/moi/etat-service?mois=2026-12-01": (200, try fixture("etat_service"))])
        let l = try await client(s).paieMonEtatService("2026-12-01")
        XCTAssertEqual(l.count, 1)
        XCTAssertEqual(PaieMonService.libelleEtat(l[0].etat), "Préparé")
        XCTAssertTrue(PaieMonService.contestable(l[0]))
        XCTAssertFalse(PaieMonService.contestable(MonEtatService(etatId: "e", mois: "2026-12-01", etat: "arrete")))
        XCTAssertEqual(PaieMonService.phraseLigne(l[0].lignes[0]), "Absence du 3 décembre 2026 au 4 décembre 2026")
        XCTAssertEqual(PaieMonService.phraseLigne(l[0].lignes[1]), "Suppléance le 10 décembre 2026 · 3,50 h")
        XCTAssertEqual(PaieMonService.moisEnLettres(l[0].mois), "décembre 2026")
    }

    func testContestationEnvoyeeAvecObjetNettoye() async throws {
        let s = FauxServeur(["POST /rh/etats/\(etat)/contestations": (200, try fixture("contestation"))])
        let c = try await client(s).paieContesterEtat(etat, ligne: ligne, objet: "  J'étais \"présent\" le 4\n ")
        XCTAssertFalse(c.traitee)
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(j, ["ligne_id": ligne, "objet": "J'étais \"présent\" le 4"])
        // Sans ligne : seul l'objet part (le serveur accepte l'absence de ligne).
        _ = try await client(s).paieContesterEtat(etat, ligne: nil, objet: "Erreur de période")
        let k = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: String]
        XCTAssertEqual(k, ["objet": "Erreur de période"])
    }

    func testChaqueRequeteEstDansLaListeBlanche() async throws {
        let s = FauxServeur([
            "GET /rh/compteurs/moi": (200, try fixture("soldes")),
            "GET /rh/moi/engagements": (200, try fixture("engagements")),
            "GET /rh/moi/etat-service?mois=2026-12-01": (200, try fixture("etat_service")),
            "POST /rh/etats/\(etat)/contestations": (200, try fixture("contestation")),
        ])
        let c = client(s)
        _ = try await c.paieMesCompteurs()
        _ = try await c.paieMesEngagements()
        _ = try await c.paieMonEtatService("2026-12-01")
        _ = try await c.paieContesterEtat(etat, ligne: nil, objet: "Erreur de période")
        let texte = try String(contentsOf: Self.racine.appendingPathComponent("routes.d/paie_mon_service.txt"), encoding: .utf8)
        let gabarits = texte.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        XCTAssertEqual(s.recues.count, 4)
        for r in s.recues {
            let chemin = String(r.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count)).components(separatedBy: "?")[0]
            let ok = gabarits.contains { g in
                let p = g.split(separator: " ", maxSplits: 1).map(String.init)
                guard p.count == 2, p[0] == r.methode else { return false }
                let a = p[1].split(separator: "/", omittingEmptySubsequences: false)
                let b = chemin.split(separator: "/", omittingEmptySubsequences: false)
                return a.count == b.count && zip(a, b).allSatisfy { x, y in (x.hasPrefix("{") && x.hasSuffix("}")) || x == y }
            }
            XCTAssertTrue(ok, "\(r.methode) \(chemin) hors de contrat/mobile/routes.d/paie_mon_service.txt")
        }
    }

    func testMoisEtReglesLimites() {
        XCTAssertEqual(PaieMonService.moisPrecedent("2026-12-17"), "2026-11-01")
        XCTAssertEqual(PaieMonService.moisPrecedent("2026-01-05"), "2025-12-01")
        XCTAssertEqual(PaieMonService.moisSuivant("2026-12-01"), "2027-01-01")
        XCTAssertEqual(PaieMonService.moisSuivant("pas une date"), "pas une date")
        XCTAssertEqual(PaieMonService.date("pas une date"), "pas une date")
        XCTAssertFalse(PaieMonService.objetValide("ab"))
        XCTAssertTrue(PaieMonService.objetValide("abc"))
        XCTAssertFalse(PaieMonService.objetValide(String(repeating: "x", count: 301)))
        XCTAssertEqual(PaieMonService.libelleNatureLigne("inconnue"), "Autre")
        XCTAssertEqual(PaieMonService.libelleRegime("nouveau_regime"), "nouveau regime")
    }
}
