import XCTest
@testable import ScolIACore

/// Campagnes de rendez-vous (AG5) et « Mes réunions » (AG7), miroir de `CampagnesRdvReunionsTest.kt`.
final class CampagnesRdvReunionsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    private func creneau(_ id: String, _ hote: String, _ libre: Bool, pris: String? = nil) -> CreneauCampagne {
        CreneauCampagne(id: id, hoteUserId: hote, hoteNom: "M. Sol", salleLibelle: nil, modalite: "presentiel",
                        debut: "2027-01-12T16:00:00Z", fin: "2027-01-12T16:10:00Z", libre: libre, dejaReserveRdvId: pris)
    }

    func testCreneauxParHote() {
        let g = CampagnesRdv.parHote([creneau("1", "a", true), creneau("2", "b", false), creneau("3", "a", false),
                                      creneau("4", "c", true, pris: "r"), creneau("5", "c", true)])
        XCTAssertEqual(g.map(\.hoteUserId), ["a", "b", "c"])
        XCTAssertEqual(g[0].reservables.map(\.id), ["1"])
        XCTAssertFalse(g[0].attentePossible)
        XCTAssertTrue(g[1].attentePossible)
        XCTAssertTrue(g[2].pris)
        XCTAssertTrue(g[2].reservables.isEmpty)
        XCTAssertFalse(g[2].attentePossible)
    }

    func testAppelsDesCampagnes() async throws {
        let s = FauxServeur([
            "GET /agenda/campagnes-ouvertes?eleve_id=e": (200, #"[{"id":"c","nom":"Rentrée","duree_min":10,"fermeture_le":null}]"#),
            "GET /agenda/campagnes/c/creneaux?eleve_id=e": (200, #"[{"id":"s","hote_user_id":"h","hote_nom":"M. Sol","salle_libelle":null,"modalite":"visio","debut":"2027-01-12T16:00:00Z","fin":"2027-01-12T16:10:00Z","libre":true,"deja_reserve_rdv_id":null}]"#),
            "POST /agenda/campagne-creneaux/s/reserver": (200, "{}"),
            "POST /agenda/campagnes/c/attente": (200, "{}"),
        ])
        let campagnes = try await client(s).campagnesOuvertes("e")
        XCTAssertEqual(campagnes[0].nom, "Rentrée")
        let creneaux = try await client(s).creneauxCampagne("c", eleveId: "e")
        XCTAssertTrue(creneaux[0].libre)
        try await client(s).reserverCreneauCampagne("s", eleveId: "e", cle: "k1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k1")
        try await client(s).inscrireAttenteCampagne("c", hoteUserId: "h", eleveId: "e")
        XCTAssertEqual(s.recues.last?.methode, "POST")
    }

    func testConvocationEmargementCompteRendu() async throws {
        let detail = #"{"id":"r","evenement_id":"v","type_reunion":"equipe","titre":"Équipe","jour":"2027-01-12","heure_debut":"17:00:00","heure_fin":"18:00:00","lieu":null,"statut_evenement":"publie","motif_annulation":null,"organisateur_nom":"Mme Roy","secretaire_nom":null,"convoquee_le":"2027-01-05T09:00:00.123456Z","compte_rendu":"brouillon","compte_rendu_diffuse_le":null,"version":1,"points":[{"intitule":"Rentrée","nature":"vote","rapporteur_user_id":null,"rapporteur_nom":null,"duree_min":15}],"participants":[],"suites":[],"je_suis_organisateur":false,"je_peux_rediger":false,"je_peux_emarger":true,"ma_presence":null,"nb_destinataires":3}"#
        let s = FauxServeur([
            "GET /agenda/reunions": (200, #"{"reunions":[{"id":"r","evenement_id":"v","type_reunion":"equipe","titre":"Équipe","jour":"2027-01-12","heure_debut":null,"etat":"convoquee"}],"mes_suites":[],"peut_creer":false}"#),
            "GET /agenda/reunions/r": (200, detail),
            "POST /agenda/reunions/r/emarger": (200, detail),
        ])
        let liste = try await client(s).mesReunions()
        XCTAssertEqual(liste.reunions[0].etat, "convoquee")
        let d = try await client(s).reunion("r")
        XCTAssertNotNil(Reunions.convocation(d))
        XCTAssertNil(Reunions.compteRenduDiffuse(d))
        XCTAssertTrue(Reunions.peutSigner(d))
        XCTAssertTrue(Reunions.quand(d.jour, d.heureDebut, d.heureFin).hasSuffix("17h00–18h00"))
        XCTAssertEqual(Reunions.point(d.points[0]), "Rentrée (Vote), 15 min")
        try await client(s).emargerReunion("r", cle: "k2")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k2")
    }
}
