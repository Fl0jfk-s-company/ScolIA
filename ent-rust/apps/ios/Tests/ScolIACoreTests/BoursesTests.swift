import XCTest
@testable import ScolIACore

/// Bourses et aides de la famille (socle 26), miroir de `BoursesTest.kt`.
final class BoursesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let dossiers = """
    [{"id":"d1","eleve_id":"e1","eleve_nom":"Martin","eleve_prenom":"Léa","annee_scolaire":"2026-2027",
      "campagne_libelle":"Bourses 2026","statut":"accordee","statut_libelle":"Bourse accordée","echelon":4,
      "montant_annuel_centimes":45001,"trimestres_centimes":[15001,15000,15000],"mode_versement":"deduction","motif_libelle":null,
      "decide_le":"2026-12-01T10:00:00Z","champ_futur":1},
     {"id":"d2","eleve_id":"e2","eleve_nom":"Martin","eleve_prenom":"Tom","annee_scolaire":"2026-2027","campagne_libelle":"Bourses 2026",
      "statut":"refusee","statut_libelle":"Bourse refusée","echelon":null,"montant_annuel_centimes":null,"trimestres_centimes":null,
      "mode_versement":null,"motif_libelle":"Des pièces justificatives manquent au dossier"}]
    """

    let aides = """
    {"primes":[{"eleve_prenom":"Léa","nature_libelle":"Prime d'internat","montant_centimes":15000,"annee_scolaire":"2026-2027"}],
     "aides_locales":[{"eleve_prenom":"Léa","dispositif_libelle":"Voyage région","financeur_libelle":"Région","cible_libelle":"Voyage scolaire",
     "montant_centimes":30000,"annee_scolaire":"2026-2027"}]}
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.bourses))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.bourses))
        let majeur = Me(userId: "u", email: "x", etablissementId: "e", role: "eleve", eleveId: "el1", eleveMajeur: true)
        XCTAssertTrue(Capacites.espace(me: majeur, droits: []).contient(.bourses))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "bourses.gerer", portee: "etablissement")]).contient(.bourses))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeLesDossiersEtLesAides() async throws {
        let s = FauxServeur(["GET /moi/bourses": (200, dossiers), "GET /moi/aides": (200, aides)])
        let d = try await client(s).mesBourses()
        XCTAssertEqual(d.count, 2)
        XCTAssertEqual(d[0].trimestresCentimes ?? [], [15001, 15000, 15000])
        XCTAssertNil(d[1].montantAnnuelCentimes)
        let a = try await client(s).mesAides()
        XCTAssertEqual(a.primes.count, 1)
        XCTAssertEqual(a.aidesLocales[0].financeurLibelle, "Région")
        XCTAssertFalse(Bourses.vide(d, a))
        XCTAssertTrue(Bourses.vide([], AidesFamille()))
    }

    func testLesMontantsRestentDesCentimesEntiers() {
        XCTAssertEqual(Bourses.euros(45001), "450,01 €")
        XCTAssertEqual(Bourses.euros(5), "0,05 €")
        XCTAssertEqual(Bourses.euros(-100), "-1,00 €")
        XCTAssertEqual(Bourses.euros(0), "0,00 €")
    }

    func testLignesDUnDossierAccordeEtDUnRefus() async throws {
        let s = FauxServeur(["GET /moi/bourses": (200, dossiers)])
        let d = try await client(s).mesBourses()
        XCTAssertEqual(Bourses.lignes(d[0]), ["Échelon : 4", "Montant annuel : 450,01 €", "Déduite de la facture de l'établissement", "1er trimestre : 150,01 €", "2e trimestre : 150,00 €", "3e trimestre : 150,00 €"])
        XCTAssertEqual(Bourses.lignes(d[1]), ["Motif : Des pièces justificatives manquent au dossier"])
    }
}
