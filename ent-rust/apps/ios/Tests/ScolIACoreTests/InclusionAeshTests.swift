import XCTest
@testable import ScolIACore

/// Inclusion (socle 35, IN4), miroir mobile de `inclusion_in4a.rs` : fixtures du contrat, requêtes émises, règles de saisie.
final class InclusionAeshTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let plages = [PlageAccompagnement(nature: "cours", jourSemaine: 1, debut: "08:00:00", fin: "10:00:00")]
        try await ContratModule.verifier("inclusion_aesh", cas: [
            "accompagnements": { _ = try await $0.inclusionAccompagnements() },
            "affecter": { _ = try await $0.inclusionAffecter(AffecterBody(eleveId: "e1", agentId: "g1", typeAccompagnement: "individuelle", minutesNotifiees: 720)) },
            "fin": { try await $0.inclusionTerminerAccompagnement("a1", FinAccompagnementBody(motif: "fin_mission")) },
            "mes_accompagnes": { _ = try await $0.mesAccompagnes() },
            "noter": { _ = try await $0.noterAccompagnement("a1", Inclusion.corpsNote("RAS")) },
            "notes": { _ = try await $0.notesAccompagnement("a1") },
            "plages": { _ = try await $0.inclusionDefinirPlages("a1", DefinirPlagesBody(plages: plages)) },
            "synthese": { _ = try await $0.inclusionSyntheseAccompagnement() },
        ])
    }

    let liste = """
    [{"id":"a1","eleve_id":"e1","nom":"Martin","prenom":"Léa","agent_id":"g1","agent_nom":"Durand Claire","type_accompagnement":"individuelle",
      "minutes_notifiees":720,"du":"2026-09-01","au":null,"motif_fin":null,"temporaire":false,
      "plages":[{"nature":"cours","jour_semaine":1,"debut":"08:00:00","fin":"10:00:00"}],"minutes_planifiees":120,"champ_futur":1},
     {"id":"a2","eleve_id":"e2","nom":"Petit","prenom":"Tom","agent_id":"g1","agent_nom":"Durand Claire","type_accompagnement":"mutualisee",
      "minutes_notifiees":300,"du":"2026-09-01","au":"2026-12-01","motif_fin":"fin_mission","temporaire":true,"plages":[],"minutes_planifiees":300}]
    """

    func testAccompagnementsSeDecodentEtSeLibellent() async throws {
        let s = FauxServeur(["GET /inclusion/accompagnements?clos=true": (200, liste)])
        let l = try await client(s).inclusionAccompagnements(clos: true)
        XCTAssertEqual(l.count, 2)
        XCTAssertTrue(l[0].enCours)
        XCTAssertFalse(l[1].enCours)
        XCTAssertEqual(InclusionAesh.titre(l[0]), "Léa Martin")
        XCTAssertEqual(InclusionAesh.detail(l[0], dateFr: dateFr), "Avec Durand Claire · 12 h notifiées, 2 h planifiées · depuis le 01/09/2026")
        XCTAssertEqual(InclusionAesh.detail(l[1], dateFr: dateFr),
                       "Avec Durand Claire · 5 h notifiées, 5 h planifiées · du 01/09/2026 au 01/12/2026 · temporaire · Fin de mission")
        XCTAssertEqual(InclusionAesh.alerteCouverture(minutesNotifiees: 720, minutesPlanifiees: 120), "Il manque 10 h par semaine par rapport à la notification.")
        XCTAssertNil(InclusionAesh.alerteCouverture(minutesNotifiees: 300, minutesPlanifiees: 300))
    }

    func testLeFiltreSeConstruitSelonLesParametres() async throws {
        let s = FauxServeur([
            "GET /inclusion/accompagnements": (200, "[]"),
            "GET /inclusion/accompagnements?eleve=e%201": (200, "[]"),
        ])
        let c = client(s)
        _ = try await c.inclusionAccompagnements()
        _ = try await c.inclusionAccompagnements(eleve: "e 1")
        XCTAssertEqual(s.recues.count, 2)
        XCTAssertTrue(s.recues.allSatisfy { $0.methode == "GET" })
    }

    func testAffecterEnvoieLeCorpsSansDateParDefaut() async throws {
        let un = """
        {"id":"a1","eleve_id":"e1","nom":"Martin","prenom":"Léa","agent_id":"g1","agent_nom":"Durand Claire","type_accompagnement":"individuelle",
         "minutes_notifiees":720,"du":"2026-09-01","au":null,"motif_fin":null,"temporaire":true,"plages":[],"minutes_planifiees":0}
        """
        let s = FauxServeur(["POST /inclusion/accompagnements": (201, un)])
        let b = InclusionAesh.corpsAffectation(eleveId: "e1", agentId: "g1", type: "individuelle", minutes: 720, du: "", temporaire: true)
        XCTAssertNil(b.du)
        let r = try await client(s).inclusionAffecter(b, cle: "k1")
        XCTAssertEqual(r.id, "a1")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let c = try corps(req)
        XCTAssertEqual(c["agent_id"] as? String, "g1")
        XCTAssertEqual(c["type_accompagnement"] as? String, "individuelle")
        XCTAssertEqual(c["minutes_notifiees"] as? Int, 720)
        XCTAssertEqual(c["temporaire"] as? Bool, true)
        XCTAssertNil(c["du"])
    }

    func testPlagesEnvoyeesEnSnakeCaseEtConflitsLus() async throws {
        let rep = """
        {"accompagnement":{"id":"a1","eleve_id":"e1","nom":"Martin","prenom":"Léa","agent_id":"g1","agent_nom":"Durand Claire","type_accompagnement":"individuelle",
        "minutes_notifiees":720,"du":"2026-09-01","au":null,"motif_fin":null,"temporaire":false,"plages":[],"minutes_planifiees":0},
        "conflits":[{"jour_semaine":1,"debut":"08:00:00","fin":"09:30:00","autre_accompagnement_id":"a2","autre_eleve_nom":"Petit","autre_eleve_prenom":"Tom"}]}
        """
        let s = FauxServeur(["POST /inclusion/accompagnements/a1/plages": (200, rep)])
        let p = PlageAccompagnement(nature: "pause_meridienne", jourSemaine: 2, debut: InclusionAesh.heureServeur(heures: 12, minutes: 0), fin: "13:30:00")
        let r = try await client(s).inclusionDefinirPlages("a1", DefinirPlagesBody(plages: [p]))
        XCTAssertEqual(InclusionAesh.libelleConflit(r.conflits[0]), "Le lundi de 8 h à 9 h 30 recoupe l'accompagnement de Tom Petit.")
        let envoyees = try XCTUnwrap(try corps(XCTUnwrap(s.recues.first))["plages"] as? [[String: Any]])
        XCTAssertEqual(envoyees[0]["jour_semaine"] as? Int, 2)
        XCTAssertEqual(envoyees[0]["debut"] as? String, "12:00:00")
        XCTAssertEqual(envoyees[0]["nature"] as? String, "pause_meridienne")
    }

    func testFinEtSyntheseUtilisentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "POST /inclusion/accompagnements/a%2F1/fin": (204, ""),
            "GET /inclusion/accompagnement-synthese": (200, #"[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","minutes_notifiees":720,"minutes_planifiees":120}]"#),
        ])
        let c = client(s)
        try await c.inclusionTerminerAccompagnement("a/1", FinAccompagnementBody(motif: "depart_eleve"))
        XCTAssertEqual(try corps(s.recues[0])["motif"] as? String, "depart_eleve")
        let y = try await c.inclusionSyntheseAccompagnement()
        XCTAssertEqual(InclusionAesh.alerteCouverture(y[0]), "Il manque 10 h par semaine par rapport à la notification.")
    }

    func testRegleDesPlages() {
        let ok = PlageAccompagnement(nature: "cours", jourSemaine: 1, debut: "08:00:00", fin: "09:00:00")
        XCTAssertNil(InclusionAesh.erreurPlages([ok]))
        XCTAssertNotNil(InclusionAesh.erreurPlages([PlageAccompagnement(nature: "cours", jourSemaine: 1, debut: "09:00:00", fin: "09:00:00")]))
        XCTAssertNotNil(InclusionAesh.erreurPlages([PlageAccompagnement(nature: "cours", jourSemaine: 8, debut: "08:00:00", fin: "09:00:00")]))
        XCTAssertNotNil(InclusionAesh.erreurPlages([PlageAccompagnement(nature: "sieste", jourSemaine: 1, debut: "08:00:00", fin: "09:00:00")]))
        XCTAssertNotNil(InclusionAesh.erreurPlages(Array(repeating: ok, count: 41)))
        XCTAssertNil(InclusionAesh.erreurPlages(Array(repeating: ok, count: 40)))
        let tri = InclusionAesh.triees([
            PlageAccompagnement(nature: "cours", jourSemaine: 3, debut: "08:00:00", fin: "09:00:00"),
            PlageAccompagnement(nature: "cours", jourSemaine: 1, debut: "10:00:00", fin: "11:00:00"),
            PlageAccompagnement(nature: "cours", jourSemaine: 1, debut: "08:00:00", fin: "09:00:00"),
        ])
        XCTAssertEqual(tri.map { "\($0.jourSemaine)-\($0.debut)" }, ["1-08:00:00", "1-10:00:00", "3-08:00:00"])
    }

    func testRegleDeLAffectation() {
        XCTAssertNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "collective", minutes: 0))
        XCTAssertNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "collective", minutes: 3600))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: nil, agentId: "g1", type: "collective", minutes: 60))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: nil, type: "collective", minutes: 60))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "duo", minutes: 60))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "collective", minutes: 3601))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "collective", minutes: -1))
        XCTAssertNotNil(InclusionAesh.erreurAffectation(eleveId: "e1", agentId: "g1", type: "collective", minutes: nil))
    }

    func testFormatsDHeureEtDeDuree() {
        XCTAssertEqual(InclusionAesh.heureServeur(heures: 8, minutes: 5), "08:05:00")
        XCTAssertEqual(InclusionAesh.jourServeur(annee: 2027, mois: 1, jour: 9), "2027-01-09")
        XCTAssertEqual(InclusionAesh.libelleDuree(45), "45 min")
        XCTAssertEqual(InclusionAesh.libelleDuree(120), "2 h")
        XCTAssertEqual(InclusionAesh.libelleDuree(95), "1 h 35")
        XCTAssertEqual(InclusionAesh.libelleDuree(65), "1 h 05")
        XCTAssertEqual(InclusionAesh.libelleMotifFin("inconnu"), "inconnu")
        XCTAssertTrue(InclusionAesh.motifsFin.allSatisfy { InclusionAesh.libelleMotifFin($0) != $0 })
    }

    func testVisibiliteReserveeALaGestion() {
        let d = InclusionAesh.declaration
        XCTAssertTrue(d.visiblePour(ContexteModule(profil: .personnel, droits: [Droit(action: "accompagnement.gerer", portee: "etablissement")], enseigne: false, dejaVisibles: [])))
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .personnel, droits: [], enseigne: false, dejaVisibles: [.aesh])))
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .famille, droits: [Droit(action: "accompagnement.gerer", portee: "etablissement")], enseigne: false, dejaVisibles: [])))
    }
}
