import XCTest
@testable import ScolIACore

/// Rencontres parents-professeurs (socle 8, S28), miroir de `RencontresTest.kt`.
final class RencontresTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let paris = TimeZone(identifier: "Europe/Paris")!

    let creneauxJson = """
    [{"enseignant_user_id":"p1","nom":"Mme Martin","matieres":"Mathématiques","champ_futur":1,"creneaux":[
      {"id":"c2","debut":"2026-12-18T17:15:00Z","fin":"2026-12-18T17:30:00Z","etat":"libre"},
      {"id":"c1","debut":"2026-12-18T17:00:00Z","fin":"2026-12-18T17:15:00Z","etat":"reserve_par_moi"},
      {"id":"c3","debut":"2026-12-18T17:30:00Z","fin":"2026-12-18T17:45:00Z","etat":"indisponible"},
      {"id":"c4","debut":"2026-12-18T17:45:00Z","fin":"2026-12-18T18:00:00Z","etat":"reserve_pour_cet_enfant"}]}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.rencontres))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.rencontres))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "rencontres.gerer", portee: "etablissement")]).contient(.rencontres))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeLesRencontresEtLesCreneaux() async throws {
        let s = FauxServeur([
            "GET /famille/rencontres": (200, #"[{"rencontre_id":"r1","titre":"Réunion de décembre","classe_libelle":"6A","eleve_id":"e1","eleve_prenom":"Léa"}]"#),
            "GET /famille/rencontres/r1/enfants/e1/creneaux": (200, creneauxJson),
        ])
        let r = try await client(s).rencontresFamille()
        XCTAssertEqual(r[0].elevePrenom, "Léa")
        let e = try await client(s).creneauxRencontre("r1", eleveId: "e1")
        XCTAssertEqual(e[0].nom, "Mme Martin")
        XCTAssertEqual(e[0].creneaux.count, 4)
    }

    func testEtatsEtTriDesCreneaux() async throws {
        let s = FauxServeur(["GET /famille/rencontres/r1/enfants/e1/creneaux": (200, creneauxJson)])
        let e = try await client(s).creneauxRencontre("r1", eleveId: "e1")
        XCTAssertEqual(Rencontres.visibles(e[0]).map(\.id), ["c1", "c2", "c4"])
        XCTAssertEqual(Rencontres.mesRendezVous(e).map(\.creneau.id), ["c1"])
        let par = Dictionary(uniqueKeysWithValues: e[0].creneaux.map { ($0.id, $0) })
        XCTAssertTrue(Rencontres.reserverPossible(par["c2"]!))
        XCTAssertFalse(Rencontres.reserverPossible(par["c1"]!))
        XCTAssertFalse(Rencontres.reserverPossible(par["c4"]!))
        XCTAssertTrue(Rencontres.annulerPossible(par["c1"]!))
        XCTAssertFalse(Rencontres.annulerPossible(par["c4"]!))
        XCTAssertEqual(Rencontres.libelleEtat("reserve_pour_cet_enfant"), "Réservé par l'autre responsable")
    }

    func testLibellesDansLeFuseauDeLAppareil() {
        let c = CreneauVu(id: "c1", debut: "2026-12-18T17:00:00Z", fin: "2026-12-18T17:15:00Z", etat: "libre")
        XCTAssertEqual(Rencontres.libelleCreneau(c, fuseau: paris), "18/12/2026 à 18h00 – 18h15")
        let e = EnseignantCreneaux(enseignantUserId: "p1", nom: "Mme Martin", matieres: "Maths", creneaux: [c])
        XCTAssertEqual(Rencontres.libelleRendezVous(e, c, fuseau: paris), "Mme Martin · 18/12/2026 à 18h00 – 18h15")
        XCTAssertEqual(Rencontres.libelleCreneau(CreneauVu(id: "c", debut: "illisible", fin: "illisible", etat: "libre"), fuseau: paris), "illisible – illisible")
    }

    func testReserverEnvoieLEnfantEtLaCle() async throws {
        let s = FauxServeur(["POST /rencontres/creneaux/c2/reserver": (200, #"{"creneau_id":"c2","rencontre_id":"r1","enseignant_user_id":"p1","enseignant_nom":"Mme Martin","debut":"2026-12-18T17:15:00Z","fin":"2026-12-18T17:30:00Z","statut":"reserve","presence":null,"eleve_prenom":"Léa"}"#)])
        let r = try await client(s).reserverCreneau("c2", eleveId: "e1", cle: "k1")
        XCTAssertEqual(Rencontres.libelleResultat(r), "Rendez-vous enregistré avec Mme Martin.")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(Set(j.keys), ["eleve_id"])
        XCTAssertEqual(j["eleve_id"] as? String, "e1")
    }

    func testAnnulerNEnvoieAucunMotif() async throws {
        let s = FauxServeur(["POST /rencontres/creneaux/c1/annuler": (200, #"{"creneau_id":"c1","rencontre_id":"r1","enseignant_user_id":"p1","enseignant_nom":"Mme Martin","debut":"2026-12-18T17:00:00Z","fin":"2026-12-18T17:15:00Z","statut":"libre"}"#)])
        let r = try await client(s).annulerCreneau("c1", cle: "k2")
        XCTAssertEqual(Rencontres.libelleResultat(r), "Rendez-vous annulé.")
        XCTAssertEqual(String(data: try XCTUnwrap(s.recues.first?.corps), encoding: .utf8), "{}")
    }

    func testIntentionsStablesParCreneauEtEnfant() {
        XCTAssertEqual(Rencontres.intentionReserver(creneauId: "c2", eleveId: "e1"), Rencontres.intentionReserver(creneauId: "c2", eleveId: "e1"))
        XCTAssertNotEqual(Rencontres.intentionReserver(creneauId: "c2", eleveId: "e1"), Rencontres.intentionReserver(creneauId: "c2", eleveId: "e2"))
        XCTAssertNotEqual(Rencontres.intentionReserver(creneauId: "c2", eleveId: "e1"), Rencontres.intentionAnnuler(creneauId: "c2"))
    }
}
