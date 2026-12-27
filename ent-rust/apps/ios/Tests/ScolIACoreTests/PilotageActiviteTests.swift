import XCTest
@testable import ScolIACore

/// « Mon activité » et « L'établissement en chiffres » (socle 47, lecture seule) : miroir de `PilotageActiviteTest.kt`.
final class PilotageActiviteTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testMonActiviteSeLitEnTroisLignesSansCalcul() async throws {
        let s = FauxServeur([
            "GET /pilotage/mon-activite": (200, #"{"appels_annee":140,"appels_mois":12,"cahier_annee":90,"cahier_mois":8,"notes_annee":300,"notes_mois":0}"#),
        ])
        let a = try await client(s).monActivite()
        let l = PilotageActivite.lignes(a)
        XCTAssertEqual(l.map(\.libelle), ["Appels faits", "Séances renseignées au cahier de textes", "Notes saisies"])
        XCTAssertEqual(l.map(\.phrase), ["12 ce mois-ci, 140 cette année", "8 ce mois-ci, 90 cette année", "0 ce mois-ci, 300 cette année"])
        XCTAssertTrue(s.recues.allSatisfy { $0.methode == "GET" })
    }

    func testLesPagesPublieesSeLisentTellesQueFigees() async throws {
        let s = FauxServeur([
            "GET /pilotage/publications": (200, #"[{"id":"p1","titre":"L'établissement en chiffres","presentation":"","publiee_le":"18/12/2026 à 10h00","periode":"01/12/2026 au 31/12/2026","chiffres":[{"indicateur_code":"effectifs.au_jour","libelle":"élèves présents dans l'établissement","valeur":"412"}]}]"#),
        ])
        let l = try await client(s).publicationsChiffres()
        XCTAssertEqual(PilotageChiffres.entete(l[0]), "Chiffres du 01/12/2026 au 31/12/2026, publiés le 18/12/2026 à 10h00.")
        XCTAssertEqual(PilotageChiffres.ligne(l[0].chiffres[0]), "Élèves présents dans l'établissement : 412")
        XCTAssertTrue(s.recues.allSatisfy { $0.methode == "GET" })
    }

    func testLesModulesSeMontrentSelonLesDroits() {
        func espace(_ role: String, _ droits: [Droit]) -> Espace { Capacites.espace(me: me(role), droits: droits) }
        XCTAssertTrue(espace("prof", [Droit(action: "pilotage.mon_activite", portee: "etablissement")]).contient(.pilotageActivite))
        XCTAssertFalse(espace("prof", [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.pilotageActivite))
        XCTAssertFalse(espace("parent", []).contient(.pilotageActivite))
        XCTAssertFalse(espace("parent", []).contient(.pilotageChiffres))
        XCTAssertFalse(espace("prof", []).contient(.pilotageChiffres))
        XCTAssertTrue(espace("prof", [Droit(action: "pilotage.lire", portee: "etablissement")]).contient(.pilotageChiffres))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("pilotage_activite", cas: [
            "mon_activite": { _ = try await $0.monActivite() },
            "publications": { _ = try await $0.publicationsChiffres() },
            "publications_vide": { _ = try await $0.publicationsChiffres() },
        ])
    }
}
