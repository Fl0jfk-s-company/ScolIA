import XCTest
@testable import ScolIACore

/// Familles à relancer, côté vie scolaire (socle 12, AS5 mobile), miroir de `RelancesFamillesTest.kt`.
final class RelancesFamillesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let episodes = """
    [{"absence_id":"a2","eleve_id":"e2","jour_debut":"2027-03-08","jour_fin":"2027-03-09","derniere_etape":"sans_reponse","courrier_en_cours":true},
     {"absence_id":"a1","eleve_id":"e1","jour_debut":"2027-03-01","jour_fin":"2027-03-01","derniere_etape":"","courrier_en_cours":false}]
    """

    func testModulePourLaVieScolaireAvecLeDroit() {
        let droit = [Droit(action: "assiduite.suivre", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droit).contient(.relancesFamilles))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.relancesFamilles))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).contient(.relancesFamilles))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: droit).contient(.relancesFamilles))
    }

    func testLignesAvecNomsEtFicheIllisible() async throws {
        let s = FauxServeur([
            "GET /assiduite/relances/sans-reponse": (200, episodes),
            "GET /eleves/e1": (200, #"{"id":"e1","nom":"Martin","prenom":"Luc","status":"actif"}"#),
            "GET /eleves/e2": (403, "interdit"),
        ])
        let l = RelancesFamilles.ordonner(try await client(s).lignesSansReponse())
        XCTAssertEqual(l.map { $0.episode.absenceId }, ["a1", "a2"])
        XCTAssertEqual(l[0].nom, "Luc Martin")
        XCTAssertEqual(l[1].nom, "Élève")
        XCTAssertEqual(RelancesFamilles.detail(l[0].episode), "Le 01/03/2027 · Aucune relance")
        XCTAssertEqual(RelancesFamilles.detail(l[1].episode), "Du 08/03/2027 au 09/03/2027 · Sans réponse · courrier en cours")
    }

    func testLibellesEtSaisie() {
        XCTAssertEqual(RelancesFamilles.libelleCanal("telephone"), "Téléphone")
        XCTAssertEqual(RelancesFamilles.libelleIssue("ne_repond_pas"), "Ne répond pas")
        XCTAssertNil(RelancesFamilles.erreurNote("ok"))
        XCTAssertEqual(RelancesFamilles.erreurNote(String(repeating: "x", count: 301)), "La note est trop longue.")
        let e = EpisodeSansReponse(absenceId: "a1", eleveId: "e1", jourDebut: "2027-03-01", jourFin: "2027-03-01")
        XCTAssertEqual(RelancesFamilles.corps(e, canal: "sms", issue: "envoye", note: "  Message envoyé "),
                       TracerContactBody(eleveId: "e1", absenceId: "a1", canal: "sms", sens: "sortant", issue: "envoye", note: "Message envoyé"))
        XCTAssertNil(RelancesFamilles.corps(e, canal: "sms", issue: "envoye", note: " ").note)
    }

    func testTraceDUnContact() async throws {
        let s = FauxServeur(["POST /assiduite/contacts": (201, #"{"id":"c1","eleve_id":"e1","canal":"sms","sens":"sortant","issue":"envoye"}"#)])
        let e = EpisodeSansReponse(absenceId: "a1", eleveId: "e1", jourDebut: "2027-03-01", jourFin: "2027-03-01")
        let r = try await client(s).tracerContact(RelancesFamilles.corps(e, canal: "sms", issue: "envoye", note: ""), cle: "k1")
        XCTAssertEqual(r.id, "c1")
        let corps = String(data: s.recues[0].corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains("\"absence_id\":\"a1\"") && corps.contains("\"canal\":\"sms\""))
    }

    func testRefusDuServeurRemonte() async {
        let s = FauxServeur(["GET /assiduite/relances/sans-reponse": (403, "interdit")])
        do { _ = try await client(s).episodesSansReponse(); XCTFail("un refus doit remonter") } catch { XCTAssertTrue(true) }
    }
}
