import XCTest
@testable import ScolIACore

/// Suivi des évaluations mobile (socle 21, V10 et V11) : miroir de `SuiviEvaluationsTest.kt`.
final class SuiviEvaluationsTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testLesAlertesDUnCoursSeLisentParCoursEtPeriode() async throws {
        let s = FauxServeur([
            "GET /eva/v11/cours/c1/alertes?periode=p1": (200, #"""
            {"cours_id":"c1","cours_libelle":"Maths 3e A","periode_id":"p1","seuils":{"position":"normal","note_basse_m":8000},
             "effectif":24,"sous_seuil":2,"mention":"Aide à repérer.",
             "eleves":[
               {"eleve_id":"e2","nom":"Zola","prenom":"Émile","moyenne_cours_m":7250,"alertes":[{"regle":"cours_sous_seuil","libelle":"Moyenne du cours sous le seuil","faits":["7,25 sous 8,00"]}]},
               {"eleve_id":"e3","nom":"Adam","prenom":"Paul","moyenne_cours_m":null,"alertes":[]},
               {"eleve_id":"e1","nom":"Bernard","prenom":"Anne","moyenne_cours_m":6000,"alertes":[{"regle":"cours_sous_seuil","libelle":"Moyenne du cours sous le seuil","faits":[]}]}]}
            """#),
        ])
        let a = try await client(s).alertesCours(coursId: "c1", periodeId: "p1")
        XCTAssertEqual(a.coursLibelle, "Maths 3e A")
        XCTAssertEqual(SuiviEvaluations.resume(a), "2 élèves sous le seuil sur 24.")
        // Seuls les élèves avec alerte, par nom (jamais classés par moyenne).
        XCTAssertEqual(SuiviEvaluations.elevesEnAlerte(a).map(SuiviEvaluations.nomComplet), ["Anne Bernard", "Émile Zola"])
        XCTAssertEqual(s.recues.count, 1)
    }

    func testLesEvaluationsNonPublieesSeLisentEnUneRequete() async throws {
        let s = FauxServeur([
            "GET /eva/v10/non-publiees": (200, #"""
            {"jour":"2026-12-19","delai_jours":14,"evaluations":[
             {"evaluation_id":"v1","date_eval":"2026-11-20","jours":29,"cours_id":"c1","cours_libelle":"Maths 3e A","titre":"Contrôle","resultats_saisis":22,"en_cours_de_correction":false,"publication_programmee":false,"professeurs":["u1"]},
             {"evaluation_id":"v2","date_eval":"2026-12-10","jours":9,"cours_id":"c2","cours_libelle":"Histoire 4e B","titre":"Évaluation","resultats_saisis":0,"en_cours_de_correction":true,"publication_programmee":false,"professeurs":[]}]}
            """#),
        ])
        let n = try await client(s).evaluationsNonPubliees()
        XCTAssertEqual(SuiviEvaluations.resumeNonPubliees(n), "2 évaluations en attente de publication depuis plus de 14 jours.")
        XCTAssertEqual(SuiviEvaluations.retard(n.evaluations[0]), "depuis 29 jours")
        XCTAssertEqual(SuiviEvaluations.etat(n.evaluations[0]), "22 résultats saisis")
        XCTAssertEqual(SuiviEvaluations.etat(n.evaluations[1]), "En cours de correction")
        XCTAssertEqual(SuiviEvaluations.jour(n.evaluations[0].dateEval), "20/11/2026")
    }

    func testLaMoyenneSAfficheEnCentiemesSansCalculMetier() {
        XCTAssertEqual(SuiviEvaluations.moyenne(12_500), "12,50")
        XCTAssertEqual(SuiviEvaluations.moyenne(7_250), "7,25")
        XCTAssertEqual(SuiviEvaluations.moyenne(7_025), "7,03")
        XCTAssertEqual(SuiviEvaluations.moyenne(0), "0,00")
        XCTAssertEqual(SuiviEvaluations.moyenne(nil), "—")
    }

    func testLaPeriodeParDefautEstCelleDuJour() {
        let p1 = PeriodeEva(id: "p1", code: "T1", libelle: "Trimestre 1", dateDebut: "2026-09-01", dateFin: "2026-12-04")
        let p2 = PeriodeEva(id: "p2", code: "T2", libelle: "Trimestre 2", dateDebut: "2026-12-05", dateFin: "2027-03-05")
        let p3 = PeriodeEva(id: "p3", code: "T3", libelle: "Trimestre 3", dateDebut: "2027-03-06", dateFin: "2027-06-30")
        XCTAssertEqual(SuiviEvaluations.periodeParDefaut([p1, p2, p3], jour: "2026-12-19")?.id, "p2")
        // Entre deux périodes : la dernière commencée ; avant la première : la première.
        let p9 = PeriodeEva(id: "p9", code: "T9", libelle: "Plus tard", dateDebut: "2026-12-20", dateFin: "2027-01-31")
        XCTAssertEqual(SuiviEvaluations.periodeParDefaut([p1, p9], jour: "2026-12-10")?.id, "p1")
        XCTAssertEqual(SuiviEvaluations.periodeParDefaut([p2, p1], jour: "2026-08-01")?.id, "p1")
        XCTAssertNil(SuiviEvaluations.periodeParDefaut([], jour: "2026-12-19"))
    }

    func testLesLibellesDEffectifSontAccordes() {
        func a(_ eff: Int, _ sous: Int) -> AlertesCours { AlertesCours(coursId: "c", coursLibelle: "x", periodeId: "p", effectif: eff, sousSeuil: sous) }
        XCTAssertEqual(SuiviEvaluations.resume(a(0, 0)), "Aucun élève dans ce cours sur la période.")
        XCTAssertEqual(SuiviEvaluations.resume(a(5, 0)), "Aucun élève sous le seuil sur 5.")
        XCTAssertEqual(SuiviEvaluations.resume(a(5, 1)), "1 élève sous le seuil sur 5.")
        XCTAssertEqual(SuiviEvaluations.resumeNonPubliees(EvaluationsNonPubliees(jour: "2026-12-19", delaiJours: 14)), "Aucune évaluation en attente de publication depuis plus de 14 jours.")
    }

    func testLeSuiviSeMontreSelonLesDroits() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "notes.saisir", portee: "mes_classes")])
        XCTAssertTrue(prof.contient(.alertesCours))
        XCTAssertFalse(prof.contient(.evaluationsNonPubliees))
        let dir = Capacites.espace(me: me("direction"), droits: [Droit(action: "periodes.verrouiller", portee: "etablissement")])
        XCTAssertTrue(dir.contient(.evaluationsNonPubliees))
        XCTAssertFalse(dir.contient(.alertesCours))
        // Une portée « mes classes » ne donne pas la vue de direction.
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "periodes.verrouiller", portee: "mes_classes")]).contient(.evaluationsNonPubliees))
        // Ni la famille ni l'élève ne voient ces écrans, même avec des droits.
        for (role, eleve) in [("parent", nil), ("eleve", "el1")] as [(String, String?)] {
            let e = Capacites.espace(me: me(role, eleve: eleve), droits: [Droit(action: "periodes.verrouiller", portee: "etablissement")])
            XCTAssertFalse(e.contient(.alertesCours))
            XCTAssertFalse(e.contient(.evaluationsNonPubliees))
        }
        XCTAssertEqual(SuiviEvaluations.prefixeChemins, "/eva/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("suivi_evaluations", cas: [
            "alertes_cours": { _ = try await $0.alertesCours(coursId: "c1", periodeId: "p1") },
            "non_publiees": { _ = try await $0.evaluationsNonPubliees() },
        ])
    }
}
