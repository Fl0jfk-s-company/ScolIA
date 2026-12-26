import XCTest
@testable import ScolIACore

/// Historique d'une ligne d'appel et incohérences : miroir de `HistoriqueAppelTest.kt`.
final class HistoriqueAppelTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let histo = #"[{"version":1,"etat_avant":null,"etat_apres":"absent","minutes":null,"canal":"web","motif_code":"saisie","motif_texte":null,"cree_le":"2026-12-10T09:42:00Z","auteur_id":"u1"},{"version":2,"etat_avant":"absent","etat_apres":"retard","minutes":12,"canal":"hors_ligne","motif_code":"erreur_saisie","motif_texte":"Arrivé par l'accueil","cree_le":"2026-12-10T10:05:00Z"}]"#

    func testHistoriqueTrieEtLibelle() async throws {
        let s = FauxServeur(["GET /appels/a1/lignes/e1/historique": (200, histo)])
        let l = HistoriqueAppel.trier(try await client(s).historiqueLigneAppel("a1", "e1"))
        XCTAssertEqual(l.map(\.version), [2, 1])
        XCTAssertEqual(HistoriqueAppel.titre(l[0]), "Absent → En retard (12 min)")
        XCTAssertEqual(HistoriqueAppel.titre(l[1]), "Absent")
        XCTAssertEqual(HistoriqueAppel.detail(l[0]), "10/12/2026 à 11:05 · appli, hors ligne · Erreur de saisie : Arrivé par l'accueil")
        XCTAssertEqual(HistoriqueAppel.detail(l[1]), "10/12/2026 à 10:42 · web · Saisie")
        XCTAssertNil(HistoriqueAppel.libelleMotif(nil, " "))
        XCTAssertEqual(HistoriqueAppel.quand("n'importe quoi"), "n'importe quoi")
        // Horodatage à la microseconde, passage au lendemain à Paris.
        XCTAssertEqual(HistoriqueAppel.quand("2027-06-30T22:30:00.123456Z"), "01/07/2027 à 00:30")
        XCTAssertEqual(HistoriqueAppel.titre(LigneHistoriqueAppel(version: 1, etatAvant: "non_pointe", etatApres: "present_dispense")), "Non pointé → Présent, dispensé")
    }

    func testIncoherences() async throws {
        let s = FauxServeur(["GET /appels/a1/incoherences": (200, #"[{"eleve_id":"e1","code":"absent_puis_present"}]"#)])
        let l = try await client(s).incoherencesAppel("a1")
        XCTAssertEqual(HistoriqueAppel.libelleIncoherence(l[0].code), "Absent puis présent sur la même journée")
        XCTAssertEqual(HistoriqueAppel.libelleIncoherence("code_futur"), "code_futur")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("historique_appel", cas: [
            "historique": { _ = try await $0.historiqueLigneAppel("a1", "e1") },
            "incoherences": { _ = try await $0.incoherencesAppel("a1") },
        ])
    }
}
