import XCTest
@testable import ScolIACore

/// Inclusion (socle 35, IN3), miroir mobile de `inclusion_in3b.rs` : fixtures du contrat, requêtes émises, règles de saisie.
final class InclusionMesuresTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps ?? Data()) as? [String: Any] ?? [:]
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("inclusion_mesures", cas: [
            "application": { try await $0.inclusionNoterApplication(NoterApplicationBody(eleveId: "e1", code: "tiers_temps", statut: "appliquee")) },
            "lecture": { _ = try await $0.lireMesures("e1") },
            "mes_signalements": { _ = try await $0.inclusionMesSignalements() },
            "non_lues": { _ = try await $0.inclusionMesuresNonLues() },
            "repondre": { try await $0.inclusionTraiterSignalement("s1", ReponseSignalementBody(reponse: "corrigee")) },
            "signalements": { _ = try await $0.inclusionSignalements() },
            "signaler": { _ = try await $0.inclusionSignaler(SignalerBody(eleveId: "e1", code: "tiers_temps")) },
            "synthese": { _ = try await $0.inclusionSyntheseApplication() },
        ])
    }

    func testListesDecodeesDepuisLeJsonDuServeur() async throws {
        let s = FauxServeur([
            "GET /inclusion/mesures/non-lues": (200, #"[{"version_id":"v1","eleve_id":"e1","nom":"Martin","prenom":"Léa","en_vigueur_du":"2026-11-02","jours":12,"a_relancer":true}]"#),
            "GET /inclusion/mesures/application/synthese": (200, #"[{"eleve_id":"e1","nom":"Martin","prenom":"Léa","code":"tiers_temps","libelle":"Tiers temps","appliquees":8,"impossibles":2}]"#),
            "GET /inclusion/mesures/mes-signalements": (200, #"[{"id":"s1","code":"tiers_temps","libelle":"Tiers temps","signale_le":"2026-12-10T09:00:00Z","traite_le":"2026-12-12T09:00:00Z","reponse":"expliquee"},{"id":"s2","code":"x","libelle":"X","signale_le":"2026-12-14T09:00:00Z","traite_le":null,"reponse":null}]"#),
        ])
        let c = client(s)
        let v = try await c.inclusionMesuresNonLues()
        XCTAssertEqual(InclusionMesures.libelleRelance(v[0]), "En vigueur depuis 12 jours, jamais lues : à relancer")
        let y = try await c.inclusionSyntheseApplication()
        XCTAssertEqual(InclusionMesures.libelleSynthese(y[0]), "8 applications, 2 impossibles sur 30 jours")
        let m = try await c.inclusionMesSignalements()
        XCTAssertEqual(InclusionMesures.etatSignalement(m[0]), "Expliqué")
        XCTAssertEqual(InclusionMesures.etatSignalement(m[1]), "En attente de réponse")
    }

    func testNoterEnvoieLeMotifSeulementPourImpossible() async throws {
        let s = FauxServeur(["POST /inclusion/mesures/application": (204, "")])
        let impossible = InclusionMesures.corpsApplication(eleveId: "e1", code: "tiers_temps", statut: "impossible", motif: "temps")
        try await client(s).inclusionNoterApplication(impossible, cle: "k1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        let c = try corps(r)
        XCTAssertEqual(c["eleve_id"] as? String, "e1")
        XCTAssertEqual(c["statut"] as? String, "impossible")
        XCTAssertEqual(c["motif"] as? String, "temps")
        let appliquee = InclusionMesures.corpsApplication(eleveId: "e1", code: "tiers_temps", statut: "appliquee", motif: "temps")
        XCTAssertNil(appliquee.motif, "une mesure appliquée n'a pas de motif")
    }

    func testSignalerEtRepondreUtilisentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "POST /inclusion/mesures/signalements": (201, #"{"id":"s9"}"#),
            "POST /inclusion/mesures/signalements/s%2F9/reponse": (204, ""),
        ])
        let c = client(s)
        let cree = try await c.inclusionSignaler(SignalerBody(eleveId: "e1", code: "tiers_temps"))
        XCTAssertEqual(cree.id, "s9")
        try await c.inclusionTraiterSignalement("s/9", ReponseSignalementBody(reponse: "sans_suite"))
        XCTAssertEqual(try corps(s.recues[1])["reponse"] as? String, "sans_suite")
    }

    func testRegleDeSaisieDeLApplication() {
        XCTAssertNil(InclusionMesures.erreurApplication(statut: "appliquee", motif: nil))
        XCTAssertNil(InclusionMesures.erreurApplication(statut: "impossible", motif: "materiel"))
        XCTAssertNotNil(InclusionMesures.erreurApplication(statut: "impossible", motif: nil))
        XCTAssertNotNil(InclusionMesures.erreurApplication(statut: "impossible", motif: "inconnu"))
        XCTAssertNotNil(InclusionMesures.erreurApplication(statut: "autre", motif: nil))
    }

    func testLibellesConnusEtInconnuRenduTelQuel() {
        XCTAssertTrue(InclusionMesures.motifs.allSatisfy { InclusionMesures.libelleMotif($0) != $0 })
        XCTAssertTrue(InclusionMesures.reponses.allSatisfy { InclusionMesures.libelleReponse($0) != $0 })
        XCTAssertTrue(InclusionMesures.statuts.allSatisfy { InclusionMesures.libelleStatut($0) != $0 })
        XCTAssertEqual(InclusionMesures.libelleMotif("nouveau"), "nouveau")
        XCTAssertEqual(InclusionMesures.libelleOrigine("famille"), "Famille")
        XCTAssertEqual(InclusionMesures.libelleOrigine("autre_origine"), "autre_origine")
    }

    func testLesCiblesFusionnentAmenagesEtAccompagnesSansDoublon() {
        let tt = MesureServie(code: "tiers_temps", libelle: "Tiers temps")
        let ordi = MesureServie(code: "ordinateur", libelle: "Ordinateur")
        let amenages = [
            EleveAmenage(eleveId: "e2", nom: "Petit", prenom: "Tom", classe: "5A", mesures: [tt]),
            EleveAmenage(eleveId: "e1", nom: "Martin", prenom: "Léa", classe: nil, mesures: [tt]),
            EleveAmenage(eleveId: "e3", nom: "Vide", prenom: "Sans", classe: nil, mesures: []),
        ]
        let accompagnes = [MonAccompagne(accompagnementId: "a1", eleveId: "e1", nom: "Martin", prenom: "Léa", typeAccompagnement: "individuelle", mesures: [tt, ordi])]
        let c = InclusionMesures.cibles(amenages: amenages, accompagnes: accompagnes)
        XCTAssertEqual(c.map(\.eleveId), ["e1", "e2"], "triés par nom, élève sans mesure écarté")
        XCTAssertEqual(c[0].mesures.map(\.code), ["tiers_temps", "ordinateur"], "pas de doublon de code")
        XCTAssertEqual(c[1].classe, "5A")
    }

    func testLesIntentionsDependentDuContenu() {
        let a = InclusionMesures.corpsApplication(eleveId: "e1", code: "c", statut: "impossible", motif: "temps")
        let b = InclusionMesures.corpsApplication(eleveId: "e1", code: "c", statut: "impossible", motif: "autre")
        XCTAssertNotEqual(InclusionMesures.intentionApplication(a), InclusionMesures.intentionApplication(b))
        XCTAssertNotEqual(InclusionMesures.intentionReponse("s1", ReponseSignalementBody(reponse: "corrigee")),
                          InclusionMesures.intentionReponse("s1", ReponseSignalementBody(reponse: "sans_suite")))
    }

    func testVisibilite() {
        let d = InclusionMesures.declaration
        func ctx(_ p: Profil, _ droits: [Droit] = [], vus: Set<Module> = []) -> ContexteModule {
            ContexteModule(profil: p, droits: droits, enseigne: false, dejaVisibles: vus)
        }
        XCTAssertTrue(d.visiblePour(ctx(.famille)))
        XCTAssertTrue(d.visiblePour(ctx(.eleve)))
        XCTAssertFalse(d.visiblePour(ctx(.personnel)))
        XCTAssertTrue(d.visiblePour(ctx(.personnel, [Droit(action: "amenagements.lire", portee: "mes_classes")])))
        XCTAssertTrue(d.visiblePour(ctx(.personnel, [Droit(action: "accompagnement.gerer", portee: "etablissement")])))
        XCTAssertFalse(d.visiblePour(ctx(.personnel, vus: [.aesh])))
    }
}
