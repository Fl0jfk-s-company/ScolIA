import XCTest
@testable import ScolIACore

/// Compétences (socle 22, C10 avec C7), miroir de `CompetencesTest.kt` : JSON tel que le serveur le sérialise, requêtes émises, règles d'écran.
final class CompetencesPersonnelTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func dateFr(_ j: String) -> String { j }

    let liste = """
    [{"id":"p1","eleve_id":"e1","element_id":"x1","element_code":"LV1","element_libelle":"Comprendre l'oral","composante":"langues",
      "date":"2026-12-01","statut":"positionne","niveau_code":"b1","niveau_libelle":"B1","echelle_code":"cecrl","motif_non_evaluable":null,
      "source":"observation","version":1,"publie":false,"annule_le":null,"element_retire":false,"champ_futur":3},
     {"id":"p2","eleve_id":"e1","element_id":"x2","element_code":"LV2","element_libelle":"S'exprimer","date":"2026-12-02","statut":"non_evaluable",
      "motif_non_evaluable":"allophone_premiere_annee","source":"observation","version":2,"publie":false,"element_retire":false}]
    """

    func p(_ id: String, _ element: String, statut: String = "positionne", niveau: String? = "b1", date: String = "2026-12-01", version: Int = 1,
           annule: Bool = false, motif: String? = nil, composante: String? = nil) -> Positionnement {
        Positionnement(id: id, elementId: element, composante: composante, date: date, statut: statut, niveauCode: niveau, motifNonEvaluable: motif,
                       version: version, annuleLe: annule ? "2026-12-02T08:00:00Z" : nil)
    }

    func testLesPositionnementsDecodentLEchelleEtLeMotif() async throws {
        let s = FauxServeur(["GET /competences/eleves/e1/positionnements": (200, liste)])
        let l = try await client(s).competencesPositionnements("e1")
        XCTAssertEqual(l[0].echelleCode, "cecrl")
        XCTAssertEqual(l[0].niveauLibelle, "B1")
        XCTAssertEqual(l[1].motifNonEvaluable, "allophone_premiere_annee")
        XCTAssertNil(l[1].niveauCode)
    }

    func testLEchelleProprePeutEtreAbsente() async throws {
        let s = FauxServeur([
            "GET /competences/elements/x1/echelle": (200, #"{"element_id":"x1","echelle":"cecrl"}"#),
            "GET /competences/elements/x2/echelle": (200, #"{"element_id":"x2","echelle":null}"#),
        ])
        let c = client(s)
        let un = try await c.competencesEchelleElement("x1")
        let deux = try await c.competencesEchelleElement("x2")
        XCTAssertEqual(un.echelle, "cecrl")
        XCTAssertNil(deux.echelle)
    }

    func testPositionnerEnvoieLeMotifAvecUneCleDIdempotence() async throws {
        let s = FauxServeur(["POST /competences/positionnements": (201,
            #"{"id":"p9","element_id":"x2","element_code":"LV2","element_libelle":"S'exprimer","date":"2026-12-12","statut":"non_evaluable","motif_non_evaluable":"adaptation_dispositif","version":1}"#)])
        let saisie = CompetencesPersonnel.verifier(eleveId: "e1", elementId: "x2", statut: "non_evaluable", niveau: nil, motif: "adaptation_dispositif", aujourdhui: "2026-12-12")
        let envoi = try XCTUnwrap(saisie.corps)
        _ = try await client(s).positionner(envoi, cle: "k1")
        let r = s.recues[0]
        let c = try corps(r)
        XCTAssertEqual(c["motif"] as? String, "adaptation_dispositif")
        XCTAssertEqual(c["statut"] as? String, "non_evaluable")
        XCTAssertEqual(c["eleve_id"] as? String, "e1")
        XCTAssertNil(c["niveau"], "pas de niveau pour un non évaluable")
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
    }

    func testUnNonEvaluableATouJoursUnMotifEtLesAutresStatutsNEnOntPas() {
        func e(_ statut: String, _ niveau: String?, _ motif: String?) -> [String: String] {
            CompetencesPersonnel.verifier(eleveId: "e", elementId: "x", statut: statut, niveau: niveau, motif: motif, aujourdhui: "2026-12-12").erreurs
        }
        XCTAssertNotNil(e("non_evaluable", nil, nil)["motif"])
        XCTAssertNotNil(e("non_evaluable", nil, "inconnu")["motif"])
        XCTAssertNotNil(e("positionne", "b1", "autre")["motif"])
        XCTAssertNotNil(e("non_evalue", nil, "autre")["motif"])
        XCTAssertTrue(e("non_evaluable", nil, "autre").isEmpty)
    }

    func testLaSaisieControleElementStatutNiveauEtDate() {
        func v(_ element: String?, _ statut: String, _ niveau: String?, date: String? = nil) -> [String: String] {
            CompetencesPersonnel.verifier(eleveId: "e", elementId: element, statut: statut, niveau: niveau, motif: nil, aujourdhui: "2026-12-12", date: date).erreurs
        }
        XCTAssertNotNil(v(nil, "positionne", "b1")["element"])
        XCTAssertNotNil(v("x", "positionne", "")["niveau"])
        XCTAssertNotNil(v("x", "non_evalue", "b1")["niveau"])
        XCTAssertNotNil(v("x", "absent", nil)["statut"], "absent et dispensé ne se saisissent pas")
        XCTAssertNotNil(v("x", "dispense", nil)["statut"])
        XCTAssertNotNil(v("x", "non_evalue", nil, date: "2026-12-13")["date"])
        XCTAssertNotNil(v("x", "non_evalue", nil, date: "hier")["date"])
        let ok = CompetencesPersonnel.verifier(eleveId: "e", elementId: "x", statut: "positionne", niveau: "b1", motif: nil, aujourdhui: "2026-12-12", date: "2026-12-10")
        XCTAssertEqual(ok.corps?.date, "2026-12-10")
        XCTAssertEqual(ok.corps?.niveau, "b1")
    }

    func testLEchelleImposeeParLElementPrimeSurCelleDeLAnnee() {
        let cecrl = EchelleCompetence(code: "cecrl", libelle: "CECRL", niveaux: [NiveauEchelle(rang: 3, code: "a2", libelle: "A2"), NiveauEchelle(rang: 2, code: "a1", libelle: "A1")])
        let echelles = [EchelleCompetence(code: "maitrise", libelle: "Maîtrise"), cecrl]
        XCTAssertEqual(CompetencesPersonnel.echelleImposee(echelles, propre: "cecrl")?.code, "cecrl")
        XCTAssertNil(CompetencesPersonnel.echelleImposee(echelles, propre: nil))
        XCTAssertNil(CompetencesPersonnel.echelleImposee(echelles, propre: "lsl"))
        XCTAssertEqual(CompetencesPersonnel.niveauxTries(cecrl).map(\.code), ["a1", "a2"])
        XCTAssertTrue(CompetencesPersonnel.aideEchelle(cecrl).contains("impose"))
        XCTAssertEqual(CompetencesPersonnel.libelleEchelle("cecrl"), "CECRL (langues vivantes)")
        XCTAssertEqual(CompetencesPersonnel.libelleEchelle(nil), "Échelle de l'année")
    }

    func testSeulsLesElementsPubliesNonRetiresEtNonBlocsSePositionnent() {
        func el(_ id: String, _ nature: String, _ ordre: Int, retire: Bool = false) -> ElementCompetence {
            ElementCompetence(id: id, nature: nature, code: "C\(id)", libelleOfficiel: "L\(id)", retireLe: retire ? "2026-11-01T00:00:00Z" : nil, ordre: ordre)
        }
        let elements = [el("3", "item", 2), el("1", "bloc", 0), el("2", "competence", 1), el("4", "item", 3, retire: true)]
        XCTAssertEqual(CompetencesPersonnel.elementsPositionnables(VersionDetail(version: VersionReferentiel(id: "v", numero: 1, etat: "publiee"), elements: elements)).map(\.id), ["2", "3"])
        XCTAssertTrue(CompetencesPersonnel.elementsPositionnables(VersionDetail(version: VersionReferentiel(id: "v", numero: 2, etat: "brouillon"), elements: elements)).isEmpty)
        let r = ReferentielCompetence(id: "r", code: "R", libelle: "Ref", versions: [VersionReferentiel(id: "a", numero: 1, etat: "retiree"), VersionReferentiel(id: "b", numero: 2, etat: "publiee")])
        XCTAssertEqual(CompetencesPersonnel.versionEnVigueur(r)?.id, "b")
    }

    func testLeMotifInterneEstLuDuPersonnel() {
        let ne = p("1", "1", statut: "non_evaluable", niveau: nil, motif: "allophone_premiere_annee")
        XCTAssertTrue(CompetencesPersonnel.phrasePersonnel(ne, dateFr: dateFr).contains("motif interne : élève allophone"))
    }

    func testLePersonnelVoitToutLesAnnulesEnDernier() {
        let l = CompetencesPersonnel.classer([p("1", "1", date: "2026-12-09", annule: true), p("2", "2", date: "2026-12-01"), p("3", "3", date: "2026-12-05")])
        XCTAssertEqual(l.map(\.id), ["3", "2", "1"])
    }

    func testLeModuleEstProposeSeulementAQuiEvalue() {
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.positionnerCompetences))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.positionnerCompetences))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.positionnerCompetences))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "competences.evaluer", portee: "mes_classes")]).contient(.positionnerCompetences))
    }
}
