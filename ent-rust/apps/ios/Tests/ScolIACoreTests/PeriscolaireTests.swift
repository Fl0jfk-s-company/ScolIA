import XCTest
@testable import ScolIACore

/// Périscolaire et transports (socle 43) : miroir de `PeriscolaireTest.kt`.
final class PeriscolaireTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let activite = """
    [{"id":"a1","code":"echecs","libelle":"Club échecs","nature":"club","site_id":null,"responsable_agent_id":null,
      "places":20,"inscrits":12,"en_attente":3,"places_restantes":8,"jours":[3,1],"heure_debut":"17:00:00","heure_fin":"18:30:00",
      "du":"2026-09-01","au":"2027-06-01","tarif_centimes":1250,"etat":"ouverte","champ_futur":1}]
    """

    func testActivitesDecodeLaReponseDuServeur() async throws {
        let s = FauxServeur(["GET /periscolaire/activites": (200, activite)])
        let a = try await client(s).activitesPeriscolaires()[0]
        XCTAssertEqual(Periscolaire.phraseEffectif(a), "12 sur 20 (3 en attente)")
        XCTAssertEqual(Periscolaire.phraseHoraire(a), "Lundi, mercredi, de 17:00 à 18:30")
    }

    func testLaListeProposeeALAppelVientDuServeur() async throws {
        let rep = #"[{"id":"p1","eleve_id":"e3","eleve_libelle":"Noé Martin","etat":"inscrit","ponctuel":true}]"#
        let s = FauxServeur(["GET /periscolaire/seances/s1/attendus": (200, rep)])
        let l = try await client(s).attendusSeance("s1")
        XCTAssertEqual(Periscolaire.inscritsAppeles(l).map(\.eleveId), ["e3"])
    }

    func testAppelEnvoieUnStatutParInscritAvecLaCle() async throws {
        let rep = #"{"seance":{"id":"s1","activite_id":"a1","jour":"2026-12-01","etat":"tenue"},"presences":[{"eleve_id":"e1","statut":"present","eleve_libelle":"Léa Durand"}]}"#
        let s = FauxServeur(["POST /periscolaire/seances/s1/appel": (200, rep)])
        let corps = Periscolaire.corpsAppel(["e2": "absent", "e1": "present"])
        let r = try await client(s).faireAppelActivite("s1", corps, cle: "k1")
        XCTAssertEqual(r.seance.etat, "tenue")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let obj = try JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any]
        let l = try XCTUnwrap(obj?["presences"] as? [[String: Any]])
        XCTAssertEqual(l.compactMap { $0["eleve_id"] as? String }, ["e1", "e2"])
    }

    func testSeancesAAppelerPasseesOuDuJourSansLesAnnulees() {
        func s(_ id: String, _ j: String, _ e: String) -> SeanceActivite { SeanceActivite(id: id, activiteId: "a1", jour: j, etat: e) }
        let l = Periscolaire.seancesAAppeler(
            [s("1", "2026-12-01", "tenue"), s("2", "2026-12-03", "prevue"), s("3", "2026-12-02", "annulee"), s("4", "2026-12-09", "prevue")],
            aujourdhui: "2026-12-05")
        XCTAssertEqual(l.map { $0.id }, ["2", "1"])
        XCTAssertEqual(Periscolaire.libelleEtatSeance(l[0]), "À appeler")
        XCTAssertEqual(Periscolaire.libelleEtatSeance(l[1]), "Appel fait")
    }

    func testStatutsDeDepartPresentsSaufAppelDejaFaitEtAttenteExclue() {
        let insc = [
            InscriptionActivite(id: "i1", eleveId: "e1", etat: "inscrit", eleveLibelle: "Zoé B"),
            InscriptionActivite(id: "i2", eleveId: "e2", etat: "inscrit", eleveLibelle: "Alice A"),
            InscriptionActivite(id: "i3", eleveId: "e3", etat: "attente", eleveLibelle: "Marc C"),
        ]
        let appel = AppelActivite(seance: SeanceActivite(id: "s1", activiteId: "a1", jour: "2026-12-01", etat: "tenue"),
                                  presences: [PresenceActivite(eleveId: "e2", statut: "absent")])
        let st = Periscolaire.statutsInitiaux(inscrits: insc, appel: appel)
        XCTAssertEqual(st, ["e1": "present", "e2": "absent"])
        XCTAssertEqual(Periscolaire.inscritsAppeles(insc).map { $0.eleveLibelle }, ["Alice A", "Zoé B"])
        XCTAssertEqual(Periscolaire.resume(st), "1 présent, 1 absent, 0 excusé")
    }

    func testLIntentionDependDeLaSeanceEtDesStatuts() {
        let a = Periscolaire.corpsAppel(["e1": "present"])
        let b = Periscolaire.corpsAppel(["e1": "absent"])
        XCTAssertEqual(Periscolaire.intention(seanceId: "s1", a), Periscolaire.intention(seanceId: "s1", Periscolaire.corpsAppel(["e1": "present"])))
        XCTAssertNotEqual(Periscolaire.intention(seanceId: "s1", a), Periscolaire.intention(seanceId: "s1", b))
        XCTAssertNotEqual(Periscolaire.intention(seanceId: "s1", a), Periscolaire.intention(seanceId: "s2", a))
    }

    func testMonteesDecodeRegroupeParArretEtTraceLeTrajet() async throws {
        let ligne = """
        [{"id":"l1","code":"l12","libelle":"Ligne 12","organisateur":"region","ferme_le":null,"abonnes":2,
          "arrets":[{"id":"r1","ordre":1,"libelle":"Mairie","heure_matin":"07:30:00","heure_soir":"17:40:00"},{"id":"r2","ordre":2,"libelle":"Collège","heure_matin":null,"heure_soir":null}]}]
        """
        let montees = #"[{"eleve_id":"e1","abonnement_id":"b1","arret_montee_id":"r1","arret_descente_id":"r2","eleve_libelle":"Léa Durand"}]"#
        let s = FauxServeur([
            "GET /transports/lignes": (200, ligne),
            "GET /transports/lignes/l1/montees?jour=2026-12-07&arret_id=r1": (200, montees),
        ])
        let c = client(s)
        let l = try await c.lignesTransport()[0]
        let m = try await c.monteesTransport("l1", jour: "2026-12-07", arretId: "r1")
        XCTAssertEqual(Periscolaire.trajet(m[0], ligne: l), "Mairie → Collège")
        XCTAssertEqual(Periscolaire.heureCourte(l.arrets[0].heureMatin), "07:30")
        XCTAssertEqual(Periscolaire.heureCourte(l.arrets[1].heureMatin), "")
        let g = Periscolaire.parArret(m, ligne: l)
        XCTAssertEqual(g.count, 1)
        XCTAssertEqual(g[0].arret.libelle, "Mairie")
    }

    func testModulesSelonLesDroits() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "periscolaire.lire", portee: "etablissement")])
        XCTAssertTrue(prof.contient(.periscolaire))
        XCTAssertFalse(prof.contient(.transport))
        let cpe = Capacites.espace(me: me("cpe"), droits: [Droit(action: "transport.lire", portee: "etablissement"), Droit(action: "periscolaire.gerer", portee: "etablissement")])
        XCTAssertTrue(cpe.contient(.periscolaire) && cpe.contient(.transport))
        XCTAssertEqual(cpe.modules.last, .profil)
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.periscolaire))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.transport))
    }

    func testFamilleInscriptionEtLibelles() {
        let act = ActivitePeriscolaire(id: "a", libelle: "Étude")
        let a = ActiviteFamille(eleveId: "e", activite: act, inscriptionId: "i", inscriptionEtat: "attente")
        XCTAssertTrue(PeriscolaireFamille.inscrit(a))
        XCTAssertFalse(PeriscolaireFamille.inscrit(ActiviteFamille(eleveId: "e", activite: act)))
        XCTAssertEqual(PeriscolaireFamille.libelleEtat("attente"), "Liste d'attente")
        XCTAssertEqual(PeriscolaireFamille.libelleEtat("proposee"), "Une place vous est proposée")
        let s = SeanceFamille(eleveId: "e", eleveLibelle: "Léa", activiteLibelle: "Étude", jour: "2026-12-07", heureDebut: "17:00:00", heureFin: "18:00:00", etat: "annulee")
        XCTAssertEqual(PeriscolaireFamille.libelleSeance(s), "Léa · Étude · 17:00–18:00 · ANNULÉE")
    }

    func testPerturbationLibelle() {
        XCTAssertEqual(PerturbationsTransport.libelle(PerturbationTransport(ligneLibelle: "Ligne 12", nature: "retard", retardMinutes: 15, elevesConcernes: 2)), "Ligne 12 : retard d'environ 15 min (2 élèves)")
        XCTAssertEqual(PerturbationsTransport.libelle(PerturbationTransport(ligneLibelle: "L", nature: "greve", elevesConcernes: 1)), "L : grève (1 élève)")
    }
}
