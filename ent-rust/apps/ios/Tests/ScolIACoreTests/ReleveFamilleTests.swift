import XCTest
@testable import ScolIACore

/// Évaluations (relevé expliqué, à venir, rattrapages, V7), miroir de `ReleveFamilleTest.kt` :
/// JSON tel que le serveur le sérialise, requêtes émises, mise en forme. Aucun calcul de moyenne : tout vient du serveur.
final class ReleveFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    let releve = """
    {"eleve_id":"e1","periode_id":"t1","periode_libelle":"Trimestre 1","echelle_m":20000,"etat_periode":"ouverte",
     "provisoire":true,"mention_provisoire":"Moyenne provisoire",
     "calendrier":{"date_debut":"2026-09-01","date_fin":"2026-12-18","date_arret":null,"date_conseil":"2026-12-15"},
     "matieres":[{"matiere_id":"m1","matiere_libelle":"Mathématiques","moyenne_m":14500,"coef_m":3000,"hors_moyenne_generale":false,
       "explication":["2 notes comptent, coefficients 1 et 2."],
       "resultats":[{"evaluation_id":"v1","titre":"Contrôle 1","date_eval":"2026-10-10","statut":"note","abreviation":"","valeur_m":13000,"bareme_m":20000,"coef_m":1000,
          "commentaire":"Bien","stats":{"effectif":24,"moyenne_m":11250,"min_m":4000,"max_m":19000,"mediane_m":11000},"revision_possible":true},
         {"evaluation_id":"v2","titre":"Contrôle 2","date_eval":"2026-11-10","statut":"absent","abreviation":"Abs","valeur_m":null,"bareme_m":20000,"coef_m":2000,
          "commentaire":null,"stats":null,"revision_possible":false}]}],
     "moyenne_generale_m":14500,"explication_generale":["Moyenne des matières pondérée par les coefficients."],
     "retirees":[{"evaluation_id":"v3","titre":"DS","date_eval":"2026-11-20","matiere_libelle":"Histoire","mention":"résultats retirés pour vérification"}],
     "champ_futur":1}
    """

    func testLeReleveSeDecodeSansRienRecalculer() async throws {
        let s = FauxServeur(["GET /eva/v7/eleves/e1/releve?periode_id=t1": (200, releve)])
        let r = try await client(s).releveExplique("e1", periode: "t1")
        XCTAssertTrue(r.provisoire)
        XCTAssertEqual(FamilleEvaluations.moyenne(r.moyenneGeneraleM), "14,5")
        let m = r.matieres[0]
        XCTAssertEqual(FamilleEvaluations.moyenne(m.moyenneM), "14,5")
        XCTAssertEqual(FamilleEvaluations.texteResultat(m.resultats[0]), "13,0 / 20,0")
        XCTAssertEqual(FamilleEvaluations.texteResultat(m.resultats[1]), "Abs")
        XCTAssertEqual(FamilleEvaluations.moyenne(nil), "—")
        XCTAssertEqual(FamilleEvaluations.phraseStats(try XCTUnwrap(m.resultats[0].stats)),
                       "Classe (24 élèves notés) : moyenne 11,3, de 4,0 à 19,0, médiane 11,0")
        XCTAssertEqual(r.retirees.count, 1)
        XCTAssertTrue(m.resultats[0].revisionPossible)
    }

    func testLesPointsArrondissentAuDixiemeEnVirguleFrancaise() {
        XCTAssertEqual(FamilleEvaluations.points(12500), "12,5")
        XCTAssertEqual(FamilleEvaluations.points(0), "0,0")
        XCTAssertEqual(FamilleEvaluations.points(12250), "12,3")
        XCTAssertEqual(FamilleEvaluations.points(11950), "12,0")
        XCTAssertEqual(FamilleEvaluations.points(-1500), "−1,5")
        XCTAssertEqual(FamilleEvaluations.points(-10), "0,0")
    }

    func testLaMedianeNEstDiteQueSiLeServeurLEnvoie() {
        let s = StatsFamille(effectif: 12, moyenneM: 10000, minM: 5000, maxM: 15000)
        XCTAssertFalse(FamilleEvaluations.phraseStats(s).contains("médiane"))
    }

    func testAVenirDecodeEvaluationsRattrapagesEtDispenses() async throws {
        let s = FauxServeur(["GET /eva/v7/eleves/e1/a-venir": (200, """
        {"eleve_id":"e1","jour":"2026-12-06",
         "evaluations":[{"evaluation_id":"v9","titre":"Contrôle 3","date_eval":"2026-12-10","matiere_libelle":"Maths","bareme_m":20000,"coef_m":1000}],
         "rattrapages":[{"rattrapage_id":"r1","evaluation_titre":"Contrôle 2","matiere_libelle":"Maths","nature":"rattrapage","prevu_le":"2026-12-12",
           "heure":"13:30:00","lieu":"Salle 12","modalite":"Sur table","echeance":"2026-12-19"}],
         "dispenses":[{"matiere_libelle":"EPS","nature":"medicale","libelle":"Dispense d'EPS","du":"2026-12-01","au":null}]}
        """)])
        let a = try await client(s).aVenir("e1")
        XCTAssertEqual(a.evaluations.count, 1)
        XCTAssertEqual(FamilleEvaluations.libelleNatureRattrapage(a.rattrapages[0].nature), "Rattrapage")
        XCTAssertEqual(FamilleEvaluations.heureCourte(try XCTUnwrap(a.rattrapages[0].heure)), "13:30")
        XCTAssertNil(a.dispenses[0].au)
        XCTAssertFalse(FamilleEvaluations.avenirVide(a))
        XCTAssertTrue(FamilleEvaluations.avenirVide(AVenir(eleveId: "e1", jour: "2026-12-06")))
        XCTAssertEqual(FamilleEvaluations.libelleNatureRattrapage("inconnu"), "À passer")
    }

    func testLaPeriodeParDefautEstCelleDuJourSinonLaPlusRecente() async throws {
        let s = FauxServeur(["GET /evaluations/periodes": (200, """
        [{"id":"n1","periode_annee_id":"t1","code":"T1","libelle":"Trimestre 1","date_debut":"2026-09-01","date_fin":"2026-12-18","statut":"ouverte"},
         {"id":"n2","periode_annee_id":"t2","code":"T2","libelle":"Trimestre 2","date_debut":"2026-12-19","date_fin":"2027-03-20","statut":"ouverte"},
            {"id":"n3","code":"T3","libelle":"Trimestre 3","date_debut":"2027-03-21","date_fin":"2027-07-04","statut":"ouverte"}]
        """)])
        let l = try await client(s).periodesReleve()
        // Le relevé attend la période de l'année ; une période de notes sans correspondance n'est pas proposée.
        XCTAssertEqual(l.map(\.id), ["t1", "t2"])
        XCTAssertEqual(FamilleEvaluations.periodeParDefaut(l, jour: "2026-12-06")?.id, "t1")
        XCTAssertEqual(FamilleEvaluations.periodeParDefaut(l, jour: "2027-07-01")?.id, "t2")
        XCTAssertNil(FamilleEvaluations.periodeParDefaut([], jour: "2026-12-06"))
    }

    func testLeGlossaireSeDecode() async throws {
        let s = FauxServeur(["GET /eva/v7/glossaire": (200,
            #"[{"categorie":"statut","terme":"Absent","abreviation":"Abs","definition":"L'élève était absent."}]"#)])
        let g = try await client(s).glossaire()
        XCTAssertEqual(g[0].abreviation, "Abs")
        XCTAssertEqual(FamilleEvaluations.libelleCategorieGlossaire(g[0].categorie), "Statuts d'un résultat")
    }
}
