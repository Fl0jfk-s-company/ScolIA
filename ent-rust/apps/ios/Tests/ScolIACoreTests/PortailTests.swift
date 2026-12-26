import XCTest
@testable import ScolIACore

/// « Aujourd'hui » et « Mon accueil » (socle 29, P8 à P16), miroir de `PortailTest.kt`.
final class PortailTests: XCTestCase {
    private func page(_ json: String) throws -> PageAujourdhui {
        try ApiClient.decodeur.decode(PageAujourdhui.self, from: Data(json.utf8))
    }

    func testUneTuileSansRienADireNeSAffichePasUnePanneSeDit() throws {
        let p = try page(#"{"tuiles":[{"code":"a","titre":"À faire","etat":"ok","principal":"1 chose à faire"},{"code":"vide","titre":"V","etat":"vide"},{"code":"edt","titre":"Cours","etat":"indisponible"}]}"#)
        XCTAssertEqual(Portail.utiles(p).map(\.code), ["a", "edt"])
        XCTAssertEqual(Portail.principal(p.tuiles![2]), "Indisponible pour le moment.")
        XCTAssertEqual(Portail.chemin(discret: nil), "/portail/aujourdhui")
        XCTAssertEqual(Portail.chemin(discret: true), "/portail/aujourdhui?discret=true")
    }

    func testLeWidgetNeDitQuUnNombreEtSOublie() {
        XCTAssertEqual(Portail.texteWidget(nil), "Ouvrez ScolIA pour mettre à jour")
        XCTAssertEqual(Portail.texteWidget(0), "Rien à faire")
        XCTAssertEqual(Portail.texteWidget(1), "1 chose à faire")
        XCTAssertEqual(Portail.texteWidget(4), "4 choses à faire")
        let d = UserDefaults(suiteName: "essai.portail")
        Portail.ecrireWidget(3, dans: d)
        XCTAssertEqual(Portail.lireWidget(dans: d), 3)
        Portail.ecrireWidget(nil, dans: d)
        XCTAssertNil(Portail.lireWidget(dans: d))
    }

    func testRappelsEtTraductions() {
        XCTAssertNil(Portail.rappelValide("  "))
        XCTAssertNil(Portail.rappelValide(String(repeating: "x", count: Portail.rappelMax + 1)))
        let r = RappelPersonnel(id: "r1", texte: "Livre", echeanceLe: "2026-12-24", eleveId: "e1", eleve: "Léa D.", enRetard: true)
        XCTAssertEqual(Portail.detailRappel(r), "En retard depuis le 24/12/2026 · Léa D.")
        XCTAssertEqual(Portail.basculer(r), EcrireRappel(texte: "Livre", echeanceLe: "2026-12-24", eleveId: "e1", fait: true))
        let d = Dictionnaire(langue: "en", phrases: [PhraseTraduite(fr: "Notes", traduction: "Grades")])
        XCTAssertEqual(Portail.traduire(d, "Notes"), "Grades")
        XCTAssertEqual(Portail.traduire(d, "Inconnu"), "Inconnu")
        XCTAssertEqual(Portail.traduire(nil, "Notes"), "Notes")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("portail", cas: [
            "aujourdhui": { _ = try await $0.accueilAujourdhui() },
            "langue": { _ = try await $0.dictionnairePortail() },
            "session": {
                let s = try await $0.sessionPortail()
                XCTAssertEqual(s.porteFermee?.prevueLe, "2027-09-01")
                XCTAssertEqual(s.modules?.lectureSeule, false)
                XCTAssertEqual(s.service?.panne, false)
            },
            "preferences": { _ = try await $0.preferencesPortail() },
            "preferences_enregistrer": { _ = try await $0.reglerPortail(ReglerPortail(modeDiscret: true)) },
            "mesurer": { try await $0.mesurerPortail("accueil") },
            "rappels": { _ = try await $0.mesRappels() },
            "rappel_creer": { _ = try await $0.creerRappel(EcrireRappel(texte: "Livre")) },
            "rappel_modifier": { try await $0.modifierRappel("r1", EcrireRappel(texte: "Livre", fait: true)) },
            "rappel_supprimer": { try await $0.supprimerRappel("r1") },
            "retours": { _ = try await $0.mesRetours() },
            "retour_envoyer": { try await $0.envoyerRetour(EnvoyerRetour(nature: "idee", ecran: "mobile", texte: "Texte")) },
        ])
    }
}
