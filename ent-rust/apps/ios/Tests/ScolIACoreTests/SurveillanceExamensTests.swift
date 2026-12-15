import XCTest
@testable import ScolIACore

/// Surveillance d'examen côté personnel (socle 38, EX16 mobile), miroir de `SurveillanceExamensTest.kt`.
final class SurveillanceExamensTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let surveillances = """
    [{"id":"s2","salle_epreuve_id":"se2","epreuve_id":"e2","libelle_epreuve":"Maths","salle":"B12","role":"secretaire","debut":"2027-06-02T07:00:00Z","fin":"2027-06-02T09:00:00Z"},
     {"id":"s1","salle_epreuve_id":"se1","epreuve_id":"e1","libelle_epreuve":"Français","salle":"A3","role":"surveillant","debut":"2027-06-01T07:00:00Z","fin":"2027-06-01T10:00:00Z"}]
    """

    let appel = """
    [{"candidat_id":"c2","eleve_id":"l2","nom":"Durand","prenom":"Zoé","numero_table":2,"statut":null,"arrive_le":null,"sortie_le":null,"copie_rendue":false,"mesures":["tiers_temps","salle_separee"]},
     {"candidat_id":"c1","eleve_id":"l1","nom":"Martin","prenom":"Luc","numero_table":1,"statut":"present","arrive_le":"2027-06-01T07:05:00Z","sortie_le":null,"copie_rendue":false,"mesures":[]}]
    """

    func testModulePourLePersonnelQuiGereLesExamens() {
        let gestion = [Droit(action: "examens.session_gerer", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: gestion).contient(.surveillanceExamen))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: gestion).contient(.surveillanceExamen))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.surveillanceExamen))
    }

    func testLectureDesSurveillancesEtDeLAppel() async throws {
        let s = FauxServeur(["GET /examens/mes-surveillances": (200, surveillances), "GET /examens/salles/se1/appel": (200, appel)])
        let c = client(s)
        let l = SurveillanceExamens.ordonner(try await c.mesSurveillancesExamen())
        XCTAssertEqual(l.map(\.id), ["s1", "s2"])
        XCTAssertEqual(SurveillanceExamens.titre(l[0]), "Français · salle A3")
        XCTAssertEqual(SurveillanceExamens.detail(l[0]), "Surveillant · 01/06/2027 à 09:00 à 12:00")
        let a = SurveillanceExamens.ordonnerAppel(try await c.appelSalleExamen(l[0].salleEpreuveId))
        XCTAssertEqual(a.map(\.candidatId), ["c1", "c2"])
        XCTAssertEqual(SurveillanceExamens.resume(a), "1 présent(s) sur 2, 0 absent(s), 1 à pointer")
        XCTAssertEqual(SurveillanceExamens.libelleStatut(a[1].statut), "Pas encore pointé")
        XCTAssertEqual(a[1].mesures.map { SurveillanceExamens.libelleMesure($0) }, ["Tiers-temps", "Salle séparée"])
        XCTAssertTrue(SurveillanceExamens.peutSortir(a[0]))
        XCTAssertFalse(SurveillanceExamens.peutSortir(a[1]))
    }

    func testControlesDeLIncident() {
        XCTAssertEqual(SurveillanceExamens.erreurIncident("  "), "Décris ce qui s'est passé.")
        XCTAssertEqual(SurveillanceExamens.erreurIncident(String(repeating: "a", count: 601)), "La description est trop longue.")
        XCTAssertNil(SurveillanceExamens.erreurIncident("Malaise d'un candidat"))
        let i = SurveillanceExamens.corpsIncident(salleEpreuveId: "se1", nature: "malaise", description: "  Malaise ")
        XCTAssertEqual(i.description, "Malaise")
        XCTAssertEqual(SurveillanceExamens.intentionIncident(i), "exa-incident:se1:malaise:Malaise")
        XCTAssertEqual(SurveillanceExamens.intentionEmargement("c1", "present"), "exa-emargement:c1:present")
    }

    func testEnvoisAuServeur() async throws {
        let s = FauxServeur([
            "POST /examens/candidats/c1/emargement": (204, ""),
            "POST /examens/candidats/c1/sortie": (204, ""),
            "POST /examens/epreuves/e1/incidents": (201, #"{"id":"i9"}"#),
        ])
        let c = client(s)
        try await c.emargerCandidat("c1", statut: "present", cle: "k1")
        try await c.sortieCandidat("c1", copieRendue: true, abandon: false, cle: "k2")
        let cree = try await c.signalerIncidentExamen("e1", SurveillanceExamens.corpsIncident(salleEpreuveId: "se1", nature: "malaise", description: "Malaise"), cle: "k3")
        XCTAssertEqual(cree.id, "i9")
        XCTAssertEqual(s.recues.count, 3)
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["statut"] as? String, "present")
        let j1 = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: Any]
        XCTAssertEqual(j1["copie_rendue"] as? Bool, true)
        let j2 = try JSONSerialization.jsonObject(with: s.recues[2].corps!) as! [String: Any]
        XCTAssertEqual(j2["salle_epreuve_id"] as? String, "se1")
    }
}
