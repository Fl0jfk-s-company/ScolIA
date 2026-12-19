import XCTest
@testable import ScolIACore

/// Mon BTS (socle 51, PBA3-b, lecture seule), miroir de `PostbacBtsTest.kt` : décodage de la fixture, route appelée, règle de
/// visibilité et libellés.
final class PostbacBtsTests: XCTestCase {
    static let dossier: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d).appendingPathComponent("postbac_bts")
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile/postbac_bts")
    }()

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testMaPageDecodeEtSeLibelle() async throws {
        let corps = try String(contentsOf: Self.dossier.appendingPathComponent("moi.json"), encoding: .utf8)
        let s = FauxServeur(["GET /postbac/bts/moi": (200, corps)])
        let v = try await client(s).monBts()
        let c = try XCTUnwrap(v.candidatures.first)
        XCTAssertEqual(v.candidatures.count, 1)
        XCTAssertEqual(c.specialiteCode, "MCO")
        XCTAssertEqual(PostbacBts.libelleMode(c.modes[0].mode), "Contrôle en cours de formation")
        XCTAssertEqual(PostbacBts.libelleMode(c.modes[1].mode), "Épreuve ponctuelle")
        XCTAssertEqual(c.ccfAVenir.first?.epreuveCode, "E4")
        XCTAssertEqual(PostbacBts.etatCredit(c.credits[0]), "Acquis")
        XCTAssertEqual(PostbacBts.etatCredit(c.credits[1]), "Proposé, à confirmer par l'équipe")
        XCTAssertEqual(PostbacBts.totalCredits(c), "6 crédit(s) acquis sur 10")
        XCTAssertEqual(PostbacBts.libelleBenefice(v.benefices[0]), "Bénéfice de l'épreuve E4 valable jusqu'à la session 2028")
        XCTAssertEqual(PostbacBts.libelleAttestation(v.attestations[0], dateFr: "10/12/2026"), "6 crédits, conseil consulté le 10/12/2026")
        XCTAssertEqual(v.stages[0].du, "2027-01-11")
        XCTAssertEqual(s.recues.map { "\($0.methode) \($0.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count))" },
                       ["GET /postbac/bts/moi"])
    }

    func testCreditRetireAvecMotifEtNonDecide() {
        let retire = CreditBts(code: "E1", uniteCode: "U1", libelle: "Épreuve E1", credits: 4, acquis: false, motif: "Pièce invalide")
        XCTAssertEqual(PostbacBts.etatCredit(retire), "Retiré : Pièce invalide")
        XCTAssertEqual(PostbacBts.etatCredit(CreditBts(code: "E2", uniteCode: "U2", libelle: "Épreuve E2", credits: 2)), "Pas encore décidé")
        XCTAssertEqual(PostbacBts.credits(1), "1 crédit")
    }

    func testVisibleDeLEtudiantSeulement() {
        let d = PostbacBts.declaration
        func ctx(_ p: Profil) -> ContexteModule { ContexteModule(profil: p, droits: [], enseigne: false, dejaVisibles: []) }
        XCTAssertTrue(d.visiblePour(ctx(.eleve)))
        XCTAssertFalse(d.visiblePour(ctx(.famille)))
        XCTAssertFalse(d.visiblePour(ctx(.personnel)))
        XCTAssertTrue(RegistreModules.declarations.contains { $0.module == .postbacBts })
    }
}
