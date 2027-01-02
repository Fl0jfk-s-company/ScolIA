import XCTest
@testable import ScolIACore

/// Vie scolaire de l'enfant, côté famille (socle 20, lecture seule), miroir de `DisciplineFamilleTest.kt`.
final class DisciplineFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let punitions = """
    [{"id":"u1","numero":"P-1","type_libelle":"Travail supplémentaire","nature":"travail","motif":"Devoir non rendu","travail":"Refaire l'exercice 4","echeance":"2026-12-18","donnee_le":"2026-12-10T10:00:00Z","etat":"donnee","etat_libelle":"À faire","retenue_debut":null,"retenue_fin":null,"retenue_lieu":null,"reponse":null},
     {"id":"u2","numero":"P-2","type_libelle":"Retenue","nature":"retenue","motif":"Retards répétés","donnee_le":"2026-12-12T09:00:00Z","etat_libelle":"Programmée","retenue_debut":"2026-12-16T15:30:00Z","retenue_fin":"2026-12-16T16:30:00Z","retenue_lieu":"Salle 12"}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.disciplineFamille))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.disciplineFamille))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.disciplineFamille))
        XCTAssertEqual(Array(Capacites.espace(me: me("parent"), droits: []).modules.suffix(5)), [.notifications, .consultationsDossier, .signalementHarcelement, .demarches, .profil])
    }

    func testRubriqueOuverteFermeeOuInconnue() {
        var e = EnfantFamille(id: "e1", nom: "N", prenom: "P", classe: nil, peutVoirNotes: true, peutVoirVs: false, peutJustifierAbsence: false)
        XCTAssertTrue(e.ouvre("cahier"))
        e.rubriques = ["notes"]
        XCTAssertTrue(e.ouvre("notes"))
        XCTAssertFalse(e.ouvre("cahier"))
    }

    func testGardePeutVoirVs() {
        let sans = EnfantFamille(id: "e1", nom: "N", prenom: "P", classe: nil, peutVoirNotes: false, peutVoirVs: false, peutJustifierAbsence: false)
        let avec = EnfantFamille(id: "e1", nom: "N", prenom: "P", classe: nil, peutVoirNotes: false, peutVoirVs: true, peutJustifierAbsence: false)
        XCTAssertFalse(DisciplineFamille.peutLire(sans))
        XCTAssertTrue(DisciplineFamille.peutLire(avec))
    }

    func testPunitionsTrieesEtDetaillees() async throws {
        let s = FauxServeur(["GET /eleves/e1/discipline/punitions-famille": (200, punitions)])
        let l = DisciplineFamille.ordonnerPunitions(try await client(s).punitionsFamille("e1"))
        XCTAssertEqual(l.map(\.id), ["u2", "u1"])
        XCTAssertEqual(DisciplineFamille.detailPunition(l[0]), "Donnée le 12/12/2026 · Programmée")
        XCTAssertEqual(DisciplineFamille.complementsPunition(l[0]), ["Retards répétés", "Retenue le 16/12/2026 à 16:30 à 17:30, Salle 12"])
        XCTAssertEqual(DisciplineFamille.complementsPunition(l[1]), ["Devoir non rendu", "Travail à rendre : Refaire l'exercice 4 pour le 18/12/2026"])
    }

    func testProceduresEtSanction() async throws {
        let s = FauxServeur(["GET /eleves/e1/discipline/procedures-famille": (200, """
        [{"id":"d1","numero":"D-7","etat":"Décision rendue","qualite":"Représentant légal","faits_reproches":"Violence verbale","fin_delai_defense":"2026-12-05","decision_possible_le":null,"peut_deposer":false,"pieces":[],"mes_observations":[],
          "sanction":{"categorie":"exclusion","libelle":"Exclusion temporaire","duree_jours":2,"debut":"2026-12-14","fin":"2026-12-15","sursis":"non","decision_le":"2026-12-10","recours_jusqu_au":"2026-12-24","efface_prevu_le":null}}]
        """)])
        let p = try await client(s).proceduresFamille("e1")[0]
        XCTAssertEqual(DisciplineFamille.detailProcedure(p), "Procédure D-7 · Décision rendue · Représentant légal")
        XCTAssertEqual(DisciplineFamille.libelleQualite("representant_legal"), "Représentant légal")
        XCTAssertEqual(DisciplineFamille.libelleQualite("autre"), "autre")
        XCTAssertEqual(DisciplineFamille.complementsProcedure(p), [
            "Faits reprochés : Violence verbale", "Observations possibles jusqu'au 05/12/2026",
            "Sanction : Exclusion temporaire (2 jours)", "Du 14/12/2026 au 15/12/2026", "Recours possible jusqu'au 24/12/2026",
        ])
    }

    func testSuivisEnCoursDAbord() async throws {
        let s = FauxServeur(["GET /discipline/famille/eleves/e1/suivis": (200, """
        [{"numero":"S-1","motif":"comportement","ouvert_le":"2026-09-10T08:00:00Z","en_cours":false,"referent_nom":null,"entrees":[]},
         {"numero":"S-2","motif":"decrochage_scolaire","ouvert_le":"2026-11-02T08:00:00Z","en_cours":true,"referent_nom":"Mme Roux",
          "entrees":[{"nature":"point_d_etape","tenue_le":"2026-12-01","texte":"Progrès notables","signe_eleve_le":"2026-12-01","signe_representant_le":null}]}]
        """)])
        let l = DisciplineFamille.ordonnerSuivis(try await client(s).suivisFamille("e1"))
        XCTAssertEqual(l.map(\.numero), ["S-2", "S-1"])
        XCTAssertEqual(DisciplineFamille.detailSuivi(l[0]), "Ouvert le 02/11/2026 · En cours · Référent : Mme Roux")
        XCTAssertTrue(DisciplineFamille.detailSuivi(l[1]).hasSuffix("Terminé"))
        XCTAssertEqual(DisciplineFamille.ligneEntree(l[0].entrees[0]), "01/12/2026 · Point d etape : Progrès notables")
        XCTAssertEqual(DisciplineFamille.lisible("decrochage_scolaire"), "Decrochage scolaire")
    }

    func testContestationBornee() {
        XCTAssertNil(DisciplineFamille.contestation("   "))
        XCTAssertNil(DisciplineFamille.contestation(String(repeating: "a", count: DisciplineFamille.maxContestation + 1)))
        XCTAssertEqual(DisciplineFamille.contestation(" Erreur ")?.texte, "Erreur")
    }

    func testMaDisciplinePourLEleveSeul() {
        func me(_ role: String, _ eleve: String?) -> Me {
            Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
        }
        XCTAssertTrue(Capacites.espace(me: me("eleve", "el1"), droits: []).contient(.maDiscipline))
        XCTAssertFalse(Capacites.espace(me: me("parent", nil), droits: []).contient(.maDiscipline))
    }
}
