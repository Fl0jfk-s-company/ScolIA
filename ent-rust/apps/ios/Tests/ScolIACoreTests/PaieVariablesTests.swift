import XCTest
@testable import ScolIACore

/// « Mes variables de paie » (socle 49, RH-M1), miroir de `PaieVariablesTest.kt` : fixtures `contrat/mobile/paie_variables/`
/// (identiques à ce que sérialise `ent-types`, test `variables_mobiles`), requêtes émises, liste blanche, textes.
final class PaieVariablesTests: XCTestCase {
    static let racine: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d)
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile")
    }()

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.racine.appendingPathComponent("paie_variables/\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let periode = "11111111-1111-1111-1111-111111111111"
    let variable = "66666666-6666-6666-6666-666666666666"

    func testPeriodesDecodees() async throws {
        let s = FauxServeur(["GET /paie/mes-periodes": (200, try fixture("periodes"))])
        let l = try await client(s).paieMesPeriodes()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieVariables.moisEnLettres(l[0].mois), "décembre 2026")
        XCTAssertEqual(PaieVariables.libelleEtatPeriode(l[0].etat), "Ouverte")
        XCTAssertEqual(PaieVariables.libelleEtatPeriode(l[1].etat), "Arrêtée")
    }

    func testVariablesDecodeesEtPhrasees() async throws {
        let s = FauxServeur(["GET /paie/periodes/\(periode)/mes-variables": (200, try fixture("variables"))])
        let l = try await client(s).paieMesVariables(periode)
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieVariables.phraseQuantite(unite: l[0].unite, l[0].quantite), "15,00 h")
        XCTAssertEqual(PaieVariables.phraseQuantite(unite: l[1].unite, l[1].quantite), "-30,00 €")
        XCTAssertEqual(PaieVariables.libelleEtatVariable(l[0].etat), "Validée")
        XCTAssertEqual(PaieVariables.libelleSource(l[1].sourceType), "Saisie à la main")
    }

    func testContestationEnvoyeeAvecMotifNettoye() async throws {
        let s = FauxServeur(["POST /paie/variables/\(variable)/contestation": (200, try fixture("contestation"))])
        let c = try await client(s).paieContester(variable, motif: "  Pas d'avance \"ce mois-ci\"\n ")
        XCTAssertEqual(c.etat, "ouverte")
        let j = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: String]
        XCTAssertEqual(j, ["motif": "Pas d'avance \"ce mois-ci\""])
    }

    func testChaqueRequeteEstDansLaListeBlanche() async throws {
        let s = FauxServeur([
            "GET /paie/mes-periodes": (200, try fixture("periodes")),
            "GET /paie/periodes/\(periode)/mes-variables": (200, try fixture("variables")),
            "POST /paie/variables/\(variable)/contestation": (200, try fixture("contestation")),
        ])
        let c = client(s)
        _ = try await c.paieMesPeriodes()
        _ = try await c.paieMesVariables(periode)
        _ = try await c.paieContester(variable, motif: "Erreur de montant")
        let texte = try String(contentsOf: Self.racine.appendingPathComponent("routes.d/paie_variables.txt"), encoding: .utf8)
        let gabarits = texte.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        XCTAssertEqual(s.recues.count, 3)
        for r in s.recues {
            let chemin = String(r.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count)).components(separatedBy: "?")[0]
            let ok = gabarits.contains { g in
                let p = g.split(separator: " ", maxSplits: 1).map(String.init)
                guard p.count == 2, p[0] == r.methode else { return false }
                let a = p[1].split(separator: "/", omittingEmptySubsequences: false)
                let b = chemin.split(separator: "/", omittingEmptySubsequences: false)
                return a.count == b.count && zip(a, b).allSatisfy { x, y in (x.hasPrefix("{") && x.hasSuffix("}")) || x == y }
            }
            XCTAssertTrue(ok, "\(r.methode) \(chemin) hors de contrat/mobile/routes.d/paie_variables.txt")
        }
    }

    func testReglesDeContestationEtPhrasesLimites() {
        let ouverte = MaPeriodePaie(id: "p", mois: "2026-12-01", etat: "ouverte")
        let arretee = MaPeriodePaie(id: "p", mois: "2026-11-01", etat: "arretee")
        let v = MaVariablePaie(id: "v", rubriqueLibelle: "Retenue", unite: "centimes", quantite: -3000, sourceType: "manuelle", etat: "brouillon")
        XCTAssertTrue(PaieVariables.contestable(ouverte, v))
        XCTAssertFalse(PaieVariables.contestable(arretee, v))
        XCTAssertFalse(PaieVariables.contestable(ouverte, MaVariablePaie(id: "v", rubriqueLibelle: "R", unite: "centimes", quantite: 1, sourceType: "manuelle", etat: "annulee")))
        XCTAssertFalse(PaieVariables.motifValide("ab"))
        XCTAssertTrue(PaieVariables.motifValide("abc"))
        XCTAssertEqual(PaieVariables.euros(5), "0,05 €")
        XCTAssertEqual(PaieVariables.phraseQuantite(unite: "heure", -250), "-0,25 h")
        XCTAssertEqual(PaieVariables.phraseQuantite(unite: "jour", 2500), "2,500 j")
        XCTAssertEqual(PaieVariables.moisEnLettres("pas une date"), "pas une date")
    }
}
