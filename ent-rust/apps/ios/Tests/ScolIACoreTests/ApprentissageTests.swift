import XCTest
@testable import ScolIACore

/// Apprentissage (socle 51, lecture seule), miroir de `ApprentissageTest.kt` : décodage des fixtures
/// `contrat/mobile/apprentissage/` (écrites sur la forme des réponses de `ent-api/src/apprentissage_suivi.rs`), chemins
/// appelés, règle de visibilité et libellés.
final class ApprentissageTests: XCTestCase {
    static let dossier: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d).appendingPathComponent("apprentissage")
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile/apprentissage")
    }()

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.dossier.appendingPathComponent("\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testMesContratsDecodeVisitesEtEntretiens() async throws {
        let s = FauxServeur(["GET /apprentissage/mes-contrats": (200, try fixture("mes_contrats"))])
        let liste = try await client(s).mesContratsApprentissage()
        XCTAssertEqual(liste.count, 1)
        let c = liste[0]
        XCTAssertEqual(c.diplomeCode, "BTS-MCO")
        XCTAssertEqual(Apprentissage.libelleEtatContrat(c.etat), "En cours")
        XCTAssertEqual(Apprentissage.libelleEtatVisite(c.visites[0].etat), "Confirmée par le maître d'apprentissage")
        XCTAssertEqual(Apprentissage.libelleEntretien(c.entretiens[0]), "Vous avez signé ; en attente des autres parties")
    }

    func testLivretSuivisEtAlertesSeDecodent() async throws {
        let s = FauxServeur([
            "GET /apprentissage/mon-livret/c%201": (200, try fixture("mon_livret")),
            "GET /apprentissage/contrats": (200, try fixture("contrats")),
            "GET /apprentissage/alertes": (200, try fixture("alertes")),
        ])
        let c = client(s)
        let livret = try await c.monLivret("c 1")
        XCTAssertEqual(Apprentissage.niveau(livret[0].niveau), "niveau 3 sur 4")
        XCTAssertEqual(Apprentissage.libelleRole(livret[0].role), "Formateur")
        let suivis = try await c.contratsSuivis()
        XCTAssertEqual(suivis[0].prenom, "Léa")
        let alertes = try await c.alertesApprentissage()
        XCTAssertEqual(Apprentissage.libelleNature(alertes[0].nature), "Risque de rupture")
    }

    func testCalendrierDeLApprentiDecodeEtSeLibelle() async throws {
        let s = FauxServeur(["GET /apprentissage/mon-calendrier?du=2026-12-14&au=2027-01-13": (200, try fixture("mon_calendrier"))])
        let jours = try await client(s).monCalendrierAlternance(du: "2026-12-14", au: "2027-01-13")
        XCTAssertEqual(jours.count, 2)
        XCTAssertEqual(Apprentissage.libelleLieu(jours[0].lieu), "Au centre de formation")
        XCTAssertEqual(Apprentissage.libelleLieu(jours[1].lieu), "En entreprise")
    }

    func testRecapitulatifsEmployeurSeDecodentSeLibellentEtSeSignalent() async throws {
        let s = FauxServeur([
            "GET /apprentissage/mes-recaps": (200, try fixture("mes_recaps")),
            "POST /apprentissage/mes-recaps/r%203/signaler": (204, ""),
        ])
        let c = client(s)
        let r = try await c.mesRecapsEmployeur()
        XCTAssertEqual(r[0].libelle, "Envoyé à votre employeur")
        XCTAssertEqual(r[1].libelle, "Erreur signalée, en cours de vérification")
        XCTAssertEqual(r[2].libelle, "Pas encore envoyé")
        XCTAssertEqual(r[0].lignes[0].periode, "apres_midi")
        try await c.signalerRecapEmployeur("r 3", texte: "J'étais présent.")
    }

    func testVisibleDeLApprentiEtDuPersonnelQuiSuit() {
        let d = Apprentissage.declaration
        func ctx(_ p: Profil, _ actions: String...) -> ContexteModule {
            ContexteModule(profil: p, droits: actions.map { Droit(action: $0, portee: "etablissement") }, enseigne: false, dejaVisibles: [])
        }
        XCTAssertTrue(d.visiblePour(ctx(.eleve)))
        XCTAssertTrue(d.visiblePour(ctx(.personnel, "apprentissage.livret")))
        XCTAssertFalse(d.visiblePour(ctx(.personnel)), "le personnel sans le droit ne voit pas le module")
        XCTAssertFalse(d.visiblePour(ctx(.famille, "apprentissage.livret")))
        XCTAssertTrue(RegistreModules.declarations.contains { $0.module == .apprentissage })
    }
}
