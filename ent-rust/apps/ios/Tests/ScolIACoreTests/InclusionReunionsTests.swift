import XCTest
@testable import ScolIACore

/// Inclusion (socle 35, IN5a et IN5b), miroir mobile de `inclusion_in5a.rs` et `inclusion_in5b.rs` : fixtures du contrat,
/// requêtes émises, règles de saisie.
final class InclusionReunionsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("inclusion_reunions", cas: [
            "annulation": { try await $0.inclusionAnnuler("r1", AnnulerBody(motif: "sans_objet")) },
            "bilan": { _ = try await $0.inclusionSaisirBilan("r1", NouveauBilanBody(matiere: "Français", texte: "Bien.")) },
            "bilans": { _ = try await $0.inclusionBilans("r1") },
            "bilans_demande": { _ = try await $0.inclusionDemanderBilans("r1", DemanderBilansBody(limite: "2027-01-10")) },
            "compte_rendu": { _ = try await $0.inclusionAjouterCompteRendu("r1", CompteRenduBody(texte: "Point.")) },
            "comptes_rendus": { _ = try await $0.inclusionComptesRendus("r1") },
            "convoquer": { _ = try await $0.inclusionConvoquer("r1", ConvoquerBody(qualite: "professeur", agentId: "g1")) },
            "deconvoquer": { try await $0.inclusionDeconvoquer("r1", participant: "p1") },
            "diffusion": { try await $0.inclusionDiffuser("r1") },
            "mes_bilans": { _ = try await $0.inclusionMesBilansARediger() },
            "mes_convocations": { _ = try await $0.mesConvocations() },
            "planifier": { _ = try await $0.inclusionPlanifier(PlanifierBody(eleveId: "e1", nature: "ess", jour: "2027-01-12")) },
            "report": { _ = try await $0.inclusionReporter("r1", ReporterBody(jour: "2027-01-19")) },
            "reunions": { _ = try await $0.inclusionReunions(eleve: "e1") },
            "tenue": { _ = try await $0.inclusionTenir("r1", TenirBody(presences: [], decisions: [])) },
        ])
    }

    let reunion = """
    {"id":"r1","eleve_id":"e1","nom":"Martin","prenom":"Léa","nature":"ess","jour":"2027-01-12","heure":"14:30:00","lieu":"Salle 12",
     "statut":"planifiee","annulee_motif":null,"reports":2,"diffuse_le":null,
     "convoques":[{"id":"p1","qualite":"professeur","libelle":"Claire Durand","present":null},{"id":"p2","qualite":"famille","libelle":null,"present":true}],
     "decisions":[{"decision":"orientation","mesure_code":null,"mesure_libelle":null}],"champ_futur":1}
    """

    func testReunionSeDecodeEtSeLibelle() async throws {
        let s = FauxServeur(["GET /inclusion/reunions?eleve=e1": (200, "[" + reunion + "]")])
        let r = try await client(s).inclusionReunions(eleve: "e1")[0]
        XCTAssertEqual(InclusionReunions.libelleNature(r.nature), "Équipe de suivi de la scolarisation")
        XCTAssertEqual(InclusionReunions.quand(r, dateFr: dateFr), "12/01/2027 à 14 h 30 — Salle 12")
        XCTAssertEqual(InclusionReunions.libelleReports(r.reports), "Reportée 2 fois")
        XCTAssertNil(InclusionReunions.libelleReports(0))
        XCTAssertEqual(r.convoques.map(InclusionReunions.nomConvoque), ["Claire Durand", "Responsable légal"])
        XCTAssertEqual(r.convoques.map(InclusionReunions.libellePresence), ["Présence non saisie", "Présent"])
        XCTAssertEqual(r.decisions.map(InclusionReunions.libelleDecision), ["Orientation"])
        XCTAssertTrue(InclusionReunions.modifiable(r))
        XCTAssertFalse(InclusionReunions.diffusable(r))
    }

    func testPlanifierNEnvoiePasLeLieuVide() async throws {
        let s = FauxServeur(["POST /inclusion/reunions": (201, reunion)])
        let b = InclusionReunions.corpsPlanification(eleveId: "e1", nature: "ess", jour: "2027-01-12", heure: nil, lieu: "   ")
        XCTAssertNil(b.lieu)
        _ = try await client(s).inclusionPlanifier(b, cle: "k1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        let c = try corps(r)
        XCTAssertEqual(c["eleve_id"] as? String, "e1")
        XCTAssertEqual(c["jour"] as? String, "2027-01-12")
        XCTAssertNil(c["heure"])
        XCTAssertNil(c["lieu"])
    }

    func testConvoquerEtDeconvoquerUtilisentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "POST /inclusion/reunions/r1/convoques": (200, reunion),
            "DELETE /inclusion/reunions/r1/convoques/p%2F1": (204, ""),
        ])
        let c = client(s)
        let b = InclusionReunions.corpsConvocation(qualite: "autre", agentId: nil, nomExterne: "  Mme Roux, enseignante référente ")
        XCTAssertEqual(b.nomExterne, "Mme Roux, enseignante référente")
        _ = try await c.inclusionConvoquer("r1", b)
        let envoye = try corps(s.recues[0])
        XCTAssertEqual(envoye["qualite"] as? String, "autre")
        XCTAssertNil(envoye["agent_id"])
        try await c.inclusionDeconvoquer("r1", participant: "p/1")
        XCTAssertEqual(s.recues[1].methode, "DELETE")
        XCTAssertNil(s.recues[1].corps)
        XCTAssertNotNil(s.recues[1].entetes["Idempotency-Key"])
    }

    func testRegleDeConvocation() {
        XCTAssertNil(InclusionReunions.erreurConvocation(qualite: "professeur", agentId: "g1", nomExterne: nil))
        XCTAssertNil(InclusionReunions.erreurConvocation(qualite: "autre", agentId: nil, nomExterne: "Mme Roux"))
        XCTAssertNotNil(InclusionReunions.erreurConvocation(qualite: "professeur", agentId: nil, nomExterne: "  "))
        XCTAssertNotNil(InclusionReunions.erreurConvocation(qualite: "professeur", agentId: "g1", nomExterne: "Mme Roux"))
        XCTAssertNotNil(InclusionReunions.erreurConvocation(qualite: "famille", agentId: "g1", nomExterne: nil), "la famille ne se convoque pas depuis le mobile")
        XCTAssertNotNil(InclusionReunions.erreurConvocation(qualite: "autre", agentId: nil, nomExterne: String(repeating: "x", count: 81)))
    }

    func testTenueEnvoiePresencesEtDecisionsSansDoublon() async throws {
        let s = FauxServeur(["POST /inclusion/reunions/r1/tenue": (200, reunion)])
        let b = InclusionReunions.corpsTenue(presences: ["p2": false, "p1": true], decisions: ["orientation", "orientation", "mesure_ajoutee", "autre"])
        XCTAssertEqual(b.presences.map(\.participantId), ["p1", "p2"])
        XCTAssertEqual(b.decisions.map(\.decision), ["orientation", "autre"], "pas de doublon, pas de décision à mesure")
        _ = try await client(s).inclusionTenir("r1", b)
        let c = try corps(XCTUnwrap(s.recues.first))
        let p = try XCTUnwrap(c["presences"] as? [[String: Any]])
        XCTAssertEqual(p[0]["participant_id"] as? String, "p1")
        XCTAssertEqual(p[1]["present"] as? Bool, false)
    }

    func testTenueExigeUneValeurParConvoque() throws {
        let r = try ApiClient.decodeur.decode(ReunionVue.self, from: Data(reunion.utf8))
        XCTAssertNotNil(InclusionReunions.erreurTenue(r, presences: ["p1": true]))
        XCTAssertNil(InclusionReunions.erreurTenue(r, presences: ["p1": true, "p2": false]))
    }

    func testCompteRenduAvertissementEtLimites() async throws {
        let s = FauxServeur(["POST /inclusion/reunions/r1/comptes-rendus": (201, #"{"id":"c1","avertissement":true}"#)])
        let b = InclusionReunions.corpsCompteRendu("  Point sur les suites.  ")
        XCTAssertEqual(b.texte, "Point sur les suites.")
        let r = try await client(s).inclusionAjouterCompteRendu("r1", b)
        XCTAssertTrue(r.avertissement)
        XCTAssertNil(InclusionReunions.erreurCompteRendu(String(repeating: "a", count: 4000)))
        XCTAssertNotNil(InclusionReunions.erreurCompteRendu(String(repeating: "a", count: 4001)))
        XCTAssertNotNil(InclusionReunions.erreurCompteRendu("   "))
    }

    func testBilansSeDecodentEtLaSaisieEstControlee() async throws {
        let s = FauxServeur([
            "GET /inclusion/reunions/r1/bilans": (200, #"{"demande":{"reunion_id":"r1","limite":"2027-01-10"},"bilans":[{"id":"b1","auteur":"g1","matiere":"Français","texte":"Participe.","le":"2027-01-05T10:00:00Z"}]}"#),
            "GET /inclusion/mes-bilans-a-rediger": (200, #"[{"reunion_id":"r1","eleve_id":"e1","nom":"Martin","prenom":"Léa","jour":"2027-01-12","limite":"2027-01-10","deja_rediges":["Français"]}]"#),
        ])
        let c = client(s)
        let b = try await c.inclusionBilans("r1")
        XCTAssertEqual(b.demande?.limite, "2027-01-10")
        XCTAssertEqual(b.bilans[0].matiere, "Français")
        let a = try await c.inclusionMesBilansARediger()
        XCTAssertEqual(InclusionReunions.detailBilan(a[0], dateFr: dateFr), "Réunion le 12/01/2027 · à rendre avant le 10/01/2027 · déjà rédigé : Français")
        XCTAssertNil(InclusionReunions.erreurBilan(matiere: "Maths", texte: "Bien."))
        XCTAssertNotNil(InclusionReunions.erreurBilan(matiere: " ", texte: "Bien."))
        XCTAssertNotNil(InclusionReunions.erreurBilan(matiere: String(repeating: "m", count: 81), texte: "Bien."))
        XCTAssertNotNil(InclusionReunions.erreurBilan(matiere: "Maths", texte: ""))
        XCTAssertNotNil(InclusionReunions.erreurBilan(matiere: "Maths", texte: String(repeating: "a", count: 4001)))
    }

    func testPlanificationEtIntentions() {
        XCTAssertNil(InclusionReunions.erreurPlanification(eleveId: "e1", nature: "ess", jour: "2027-01-12", lieu: nil))
        XCTAssertNotNil(InclusionReunions.erreurPlanification(eleveId: nil, nature: "ess", jour: "2027-01-12", lieu: nil))
        XCTAssertNotNil(InclusionReunions.erreurPlanification(eleveId: "e1", nature: "autre", jour: "2027-01-12", lieu: nil))
        XCTAssertNotNil(InclusionReunions.erreurPlanification(eleveId: "e1", nature: "ess", jour: "", lieu: nil))
        XCTAssertNotNil(InclusionReunions.erreurPlanification(eleveId: "e1", nature: "ess", jour: "2027-01-12", lieu: String(repeating: "x", count: 121)))
        let a = InclusionReunions.intentionReport("r1", ReporterBody(jour: "2027-01-19"))
        XCTAssertNotEqual(a, InclusionReunions.intentionReport("r1", ReporterBody(jour: "2027-01-26")))
        XCTAssertNotEqual(InclusionReunions.intentionAnnulation("r1", AnnulerBody(motif: "autre")), InclusionReunions.intentionAnnulation("r2", AnnulerBody(motif: "autre")))
    }

    func testLibellesInconnusRendusTelsQuels() {
        XCTAssertEqual(InclusionReunions.libelleQualite("nouvelle"), "nouvelle")
        XCTAssertEqual(InclusionReunions.libelleMotifAnnulation("nouveau"), "nouveau")
        XCTAssertTrue(InclusionReunions.qualitesPersonnel.allSatisfy { InclusionReunions.libelleQualite($0) != $0 })
        XCTAssertTrue(InclusionReunions.motifsAnnulation.allSatisfy { InclusionReunions.libelleMotifAnnulation($0) != $0 })
    }

    func testVisibilite() {
        let d = InclusionReunions.declaration
        let gerer = [Droit(action: "accompagnement.gerer", portee: "etablissement")]
        XCTAssertTrue(d.visiblePour(ContexteModule(profil: .personnel, droits: gerer, enseigne: false, dejaVisibles: [])))
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .personnel, droits: [], enseigne: true, dejaVisibles: [])))
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .personnel, droits: [], enseigne: false, dejaVisibles: [])))
        XCTAssertFalse(d.visiblePour(ContexteModule(profil: .famille, droits: gerer, enseigne: true, dejaVisibles: [])))
    }

    func testModulesUniquesEtRangsReserves() {
        let m = [Module.inclusionMesures, .inclusionAesh, .inclusionReunions]
        XCTAssertEqual(m.map(\.ordre), [115, 116, 117])
        XCTAssertEqual(Set(m.map(\.id)).count, 3)
        for x in m { XCTAssertTrue(RegistreModules.declarations.contains { $0.module == x }, "\(x.id) absent du registre") }
    }
}
