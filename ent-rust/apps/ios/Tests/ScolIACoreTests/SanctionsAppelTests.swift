import XCTest
@testable import ScolIACore

/// Discipline D11 : exclusion, punition et incident depuis la ligne d'appel, miroir de `SanctionsAppelTest.kt`.
final class SanctionsAppelTests: XCTestCase {
    func testExclusionHorsListeTravailObligatoireEtHeureFigee() {
        let l = SanctionsAppel.types([TypePunition(id: "1", nature: "retenue", libelle: "Retenue", ordre: 2), TypePunition(id: "2", nature: "exclusion_cours", libelle: "Exclusion", ordre: 1)])
        XCTAssertEqual(l.map(\.id), ["1"])
        XCTAssertTrue(SanctionsAppel.travailObligatoire(TypePunition(id: "3", nature: "devoir_supplementaire", libelle: "Devoir")))
        XCTAssertFalse(SanctionsAppel.travailObligatoire(TypePunition(id: "1", nature: "retenue", libelle: "Retenue")))
        XCTAssertNil(SanctionsAppel.punition(typeId: "t", eleveId: "e", motif: "Motif", travail: " ", dureeMinutes: nil, travailObligatoire: true))
        XCTAssertNotNil(SanctionsAppel.punition(typeId: "t", eleveId: "e", motif: "Motif", travail: "Exercices", dureeMinutes: nil, travailObligatoire: true))
        let t0 = Date(timeIntervalSince1970: 1_800_000_000)
        let a = SanctionsAppel.incident(eleveId: "e", role: "auteur_presume", gravite: "ordinaire", faits: "Faits", maintenant: t0)!
        let b = SanctionsAppel.incident(eleveId: "e", role: "auteur_presume", gravite: "ordinaire", faits: "Faits", maintenant: t0)!
        XCTAssertEqual(SanctionsAppel.intentionIncident(a), SanctionsAppel.intentionIncident(b))
        XCTAssertNotEqual(SanctionsAppel.intentionIncident(a), SanctionsAppel.intentionIncident(SanctionsAppel.incident(eleveId: "e", role: "auteur_presume", gravite: "ordinaire", faits: "Faits", maintenant: t0.addingTimeInterval(60))!))
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testLesDroitsPilotentLesBoutonsSansOuvrirDeModule() {
        let e = Capacites.espace(me: me("prof"), droits: [Droit(action: "punitions.donner", portee: "mes_classes")])
        XCTAssertTrue(e.punit)
        XCTAssertFalse(e.incident)
        XCTAssertTrue(Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "incidents.declarer", portee: "etablissement")]).incident)
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "punitions.donner", portee: "etablissement")]).punit)
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).punit)
    }

    func testExclusionExigeMotifTravailEtAccompagnementConnu() {
        XCTAssertNil(SanctionsAppel.exclusion(eleveId: "e", motif: " ", travail: "exos", accompagnePar: "seul"))
        XCTAssertNil(SanctionsAppel.exclusion(eleveId: "e", motif: "Perturbation", travail: "", accompagnePar: "seul"))
        XCTAssertNil(SanctionsAppel.exclusion(eleveId: "e", motif: "Perturbation", travail: "exos", accompagnePar: "en_voiture"))
        XCTAssertNil(SanctionsAppel.exclusion(eleveId: "e", motif: String(repeating: "x", count: 501), travail: "exos", accompagnePar: "seul"))
        let b = SanctionsAppel.exclusion(eleveId: "e", motif: " Perturbation ", travail: " exos ", accompagnePar: "delegue")
        XCTAssertEqual(b?.motifFamille, "Perturbation")
        XCTAssertEqual(b?.travail, "exos")
    }

    func testPunitionExigeUnTypeEtUnMotifFamille() {
        XCTAssertNil(SanctionsAppel.punition(typeId: nil, eleveId: "e", motif: "Motif", travail: "", dureeMinutes: nil))
        XCTAssertNil(SanctionsAppel.punition(typeId: "t", eleveId: "e", motif: "", travail: "", dureeMinutes: nil))
        XCTAssertNil(SanctionsAppel.punition(typeId: "t", eleveId: "e", motif: "Motif", travail: "", dureeMinutes: 0))
        let b = SanctionsAppel.punition(typeId: "t", eleveId: "e", motif: "Motif", travail: "  ", dureeMinutes: 60)
        XCTAssertNil(b?.travail)
        XCTAssertEqual(b?.dureeMinutes, 60)
        XCTAssertEqual(b?.eleves.map(\.eleveId), ["e"])
    }

    func testIncidentALInstantDansLaSalleAvecLEleveEtSonRole() {
        XCTAssertNil(SanctionsAppel.incident(eleveId: "e", role: "inconnu", gravite: "ordinaire", faits: "faits"))
        XCTAssertNil(SanctionsAppel.incident(eleveId: "e", role: "victime", gravite: "grave", faits: "faits"))
        XCTAssertNil(SanctionsAppel.incident(eleveId: "e", role: "victime", gravite: "ordinaire", faits: " "))
        let t = ISO8601DateFormatter().date(from: "2027-03-08T09:30:12Z")!
        let b = SanctionsAppel.incident(eleveId: "e", role: "victime", gravite: "immediate", faits: " faits ", maintenant: t)
        XCTAssertEqual(b?.survenuLe, "2027-03-08T09:30:12Z")
        XCTAssertEqual(b?.precision, "minute")
        XCTAssertEqual(b?.lieuType, "salle")
        XCTAssertEqual(b?.faitsInternes, "faits")
        XCTAssertEqual(b?.personnes, [PersonneIncident(eleveId: "e", role: "victime")])
        XCTAssertTrue(SanctionsAppel.infoIncident(IncidentDeclare(id: "i", numero: "INC-1", etat: "declare", gravite: "immediate")).contains("direction"))
    }

    func testTypesActifsParOrdre() {
        let l = SanctionsAppel.types([TypePunition(id: "1", nature: "retenue", libelle: "Retenue", ordre: 2), TypePunition(id: "2", nature: "devoir", libelle: "Devoir", actif: false), TypePunition(id: "3", nature: "excuse", libelle: "Excuse", ordre: 1)])
        XCTAssertEqual(l.map(\.id), ["3", "1"])
    }

    func testLesEcrituresEnvoientLesBonsCheminsEtUneCle() async throws {
        let punition = #"{"id":"p1","numero":"PUN-1","eleve_id":"e1","fait_constate":false,"etat":"donnee","alertes_motif_interne":[]}"#
        let incident = #"{"id":"i1","numero":"INC-1","etat":"declare","gravite":"ordinaire","fait_constate":true,"engagement_obligatoire":false,"alertes_texte_interne":[]}"#
        let s = FauxServeur([
            "POST /appels/a1/discipline/exclusion": (201, punition),
            "POST /discipline/punitions": (201, "[\(punition)]"),
            "POST /discipline/incidents": (201, incident),
        ])
        let c = client(s)
        _ = try await c.exclureDuCours("a1", SanctionsAppel.exclusion(eleveId: "e1", motif: "Perturbation", travail: "exos", accompagnePar: "seul")!, cle: "k1")
        _ = try await c.donnerPunition(SanctionsAppel.punition(typeId: "t1", eleveId: "e1", motif: "Motif", travail: "", dureeMinutes: nil)!, cle: "k2")
        _ = try await c.declarerIncident(SanctionsAppel.incident(eleveId: "e1", role: "auteur_presume", gravite: "ordinaire", faits: "faits")!, cle: "k3")
        XCTAssertEqual(s.recues.map { $0.entetes["Idempotency-Key"] }, ["k1", "k2", "k3"])
        let corps = s.recues.map { String(data: $0.corps ?? Data(), encoding: .utf8) ?? "" }
        XCTAssertTrue(corps[0].contains("\"accompagne_par\":\"seul\""))
        XCTAssertFalse(corps[1].contains("\"travail\""))
        XCTAssertTrue(corps[2].contains("\"precision\":\"minute\"") && corps[2].contains("\"role\":\"auteur_presume\""))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("sanctions_appel", cas: [
            "types": { _ = try await $0.typesPunition() },
            "exclure": { _ = try await $0.exclureDuCours("00000000-0000-0000-0000-0000000000a1", SanctionsAppel.exclusion(eleveId: "00000000-0000-0000-0000-000000000003", motif: "Perturbation répétée", travail: "Exercices 4 à 6", accompagnePar: "delegue")!) },
            "punir": { _ = try await $0.donnerPunition(SanctionsAppel.punition(typeId: "00000000-0000-0000-0000-000000000001", eleveId: "00000000-0000-0000-0000-000000000003", motif: "Bavardages", travail: "", dureeMinutes: 60)!) },
            "incident": { _ = try await $0.declarerIncident(SanctionsAppel.incident(eleveId: "00000000-0000-0000-0000-000000000003", role: "auteur_presume", gravite: "ordinaire", faits: "Dispute en classe")!) },
        ])
    }
}
