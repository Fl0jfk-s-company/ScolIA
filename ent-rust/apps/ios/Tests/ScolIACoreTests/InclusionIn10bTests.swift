import XCTest
@testable import ScolIACore

/// Inclusion (socle 35, IN10b), miroir d'`InclusionIn10bTest.kt` : JSON tel que le serveur le sérialise, requêtes émises, règles d'affichage.
final class InclusionIn10bTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let eleves = """
    [{"eleve_id":"e1","nom":"Durand","prenom":"Léa","classe":"5A","mesures":[{"code":"tiers_temps","libelle":"Tiers-temps"}],"lu":false,"champ_futur":1},
     {"eleve_id":"e2","nom":"Martin","prenom":"Hugo","classe":null,"mesures":[],"lu":true}]
    """

    let convocation = """
    [{"reunion_id":"r1","eleve_id":"e1","nom":"Durand","prenom":"Léa","nature":"ess","jour":"2027-01-12",
      "heure":"14:30:00","lieu":"Salle 12","statut":"planifiee","qualite":"famille",
      "releve":[{"decision":"mesure_ajoutee","mesure_code":"tiers_temps","mesure_libelle":"Tiers-temps"},{"decision":"orientation","mesure_code":null,"mesure_libelle":null}],
      "modele_traduit":{"id":"m1","code":"convocation_reunion","langue":"ar","version":2,"texte":"نص","valide_le":"2026-12-01T10:00:00Z"}}]
    """

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    func testMesElevesAmenagesDecodeLaReponseDuServeur() async throws {
        let s = FauxServeur(["GET /inclusion/mes-eleves-amenages": (200, eleves)])
        let l = try await client(s).mesElevesAmenages()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(InclusionIn10b.nomComplet(l[0]), "Léa Durand")
        XCTAssertEqual(l[0].mesures[0].libelle, "Tiers-temps")
        XCTAssertFalse(l[0].lu)
        XCTAssertNil(l[1].classe)
        XCTAssertEqual(InclusionIn10b.aOuvrir(l), 1)
    }

    func testMesConvocationsSansLangueNeMetPasDeParametre() async throws {
        let s = FauxServeur(["GET /inclusion/mes-convocations": (200, "[]")])
        let l = try await client(s).mesConvocations()
        XCTAssertTrue(l.isEmpty)
        XCTAssertEqual(s.recues[0].url.absoluteString, FauxServeur.base.absoluteString + "/inclusion/mes-convocations")
    }

    func testMesConvocationsDecodeLeReleveEtLeModeleTraduit() async throws {
        let s = FauxServeur(["GET /inclusion/mes-convocations?langue=ar": (200, convocation)])
        let c = try await client(s).mesConvocations(langue: "ar")[0]
        XCTAssertEqual(InclusionIn10b.libelleNature(c.nature), "Équipe de suivi de la scolarisation")
        XCTAssertEqual(InclusionIn10b.libelleStatut(c.statut), "Prévue")
        XCTAssertEqual(InclusionIn10b.quand(c, dateFr: dateFr), "12/01/2027 à 14 h 30")
        XCTAssertEqual(c.releve?.map(InclusionIn10b.libelleDecision), ["Mesure ajoutée : Tiers-temps", "Orientation"])
        XCTAssertNotNil(InclusionIn10b.traductionAffichable(c, langue: "ar"))
        XCTAssertNil(InclusionIn10b.traductionAffichable(c, langue: "en"), "un modèle d'une autre langue n'est pas montré")
        XCTAssertNil(InclusionIn10b.traductionAffichable(c, langue: nil), "sans langue demandée, la langue de l'établissement")
    }

    func testConvocationSansHeureNiReleveNiModele() async throws {
        let s = FauxServeur(["GET /inclusion/mes-convocations": (200,
            #"[{"reunion_id":"r2","eleve_id":"e1","nom":"D","prenom":"L","nature":"suivi","jour":"2027-02-01","statut":"annulee","qualite":"eleve"}]"#)])
        let c = try await client(s).mesConvocations()[0]
        XCTAssertNil(c.heure); XCTAssertNil(c.releve); XCTAssertNil(c.modeleTraduit)
        XCTAssertEqual(InclusionIn10b.quand(c, dateFr: dateFr), "01/02/2027")
        XCTAssertEqual(InclusionIn10b.libelleStatut(c.statut), "Annulée")
        XCTAssertEqual(InclusionIn10b.libelleQualite(c.qualite), "Élève")
    }

    func testLangueDemandee() {
        for v in [nil, "fr", "FR", "", "e", "en-US", "a1"] { XCTAssertNil(InclusionIn10b.langueDemandee(v), "\(String(describing: v))") }
        XCTAssertEqual(InclusionIn10b.langueDemandee("AR"), "ar")
        XCTAssertEqual(InclusionIn10b.langueDemandee("fil"), "fil")
    }

    func testValeursInconnuesRenduesTellesQuelles() {
        XCTAssertEqual(InclusionIn10b.libelleStatut("nouveau"), "nouveau")
        XCTAssertEqual(InclusionIn10b.libelleDecision(DecisionConvocation(decision: "autre_chose")), "autre_chose")
        XCTAssertEqual(InclusionIn10b.libelleDecision(DecisionConvocation(decision: "mesure_retiree")), "Mesure retirée")
    }
}
