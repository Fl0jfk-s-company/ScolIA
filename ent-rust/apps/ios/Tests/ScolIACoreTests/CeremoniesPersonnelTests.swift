import XCTest
@testable import ScolIACore

/// Cérémonies de remise côté personnel (socle 38, EX15 mobile), miroir de `CeremoniesPersonnelTest.kt`.
final class CeremoniesPersonnelTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let ceremonies = """
    [{"id":"c3","titre":"Remise du brevet 2026","lieu":"Gymnase","a_lieu_le":"2026-10-10T16:00:00Z","etat":"tenue","invites":80},
     {"id":"c2","titre":"Remise du bac","lieu":null,"a_lieu_le":"2027-07-05T15:00:00Z","etat":"convoquee","invites":1},
     {"id":"c1","titre":"Remise du brevet","lieu":"Gymnase","a_lieu_le":"2027-06-28T16:30:00Z","etat":"preparee","invites":42}]
    """

    func testModuleReserveALaGestionDesExamens() {
        let gestion = [Droit(action: "examens.session_gerer", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("administratif"), droits: gestion).contient(.ceremoniesPersonnel))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: gestion).contient(.ceremoniesPersonnel))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.ceremoniesPersonnel))
    }

    func testListeLesProchainesDAbordPuisLesCloses() async throws {
        let s = FauxServeur(["GET /examens/ceremonies": (200, ceremonies)])
        let l = CeremoniesPersonnel.ordonner(try await client(s).ceremoniesPersonnel())
        XCTAssertEqual(l.map(\.id), ["c1", "c2", "c3"])
        XCTAssertEqual(CeremoniesPersonnel.detail(l[0]), "28/06/2027 à 18:30 · Gymnase · 42 invités · En préparation")
        XCTAssertEqual(CeremoniesPersonnel.detail(l[1]), "05/07/2027 à 17:00 · 1 invité · Convocations envoyées")
        XCTAssertEqual(CeremoniesPersonnel.libelleEtat("tenue"), "Tenue")
    }

    func testTransitionsProposeesSelonLEtat() {
        XCTAssertEqual(CeremoniesPersonnel.transitions("preparee").map(\.vers), ["convoquee", "annulee"])
        XCTAssertEqual(CeremoniesPersonnel.transitions("convoquee").map(\.vers), ["tenue", "annulee"])
        XCTAssertTrue(CeremoniesPersonnel.transitions("tenue").isEmpty)
        XCTAssertTrue(CeremoniesPersonnel.transitions("annulee").isEmpty)
        XCTAssertTrue(CeremoniesPersonnel.transitions("preparee").allSatisfy { !$0.confirmation.isEmpty })
    }

    func testReponsesEtListeSansIdentiteDesExclus() async throws {
        let s = FauxServeur([
            "GET /examens/ceremonies/c1/reponses": (200, #"{"ceremonie_id":"c1","etat":"convoquee","invites":20,"confirmees":12,"declinees":3,"attendues":5,"accords_manquants":2,"oppositions":1}"#),
            "GET /examens/ceremonies/c1/liste": (200, #"{"ceremonie_id":"c1","titre":"Remise du brevet","a_lieu_le":"2027-06-28T16:30:00Z","lignes":[{"eleve_id":"e1","nom":"Martin","prenom":"Luc"}],"non_listes":2}"#),
        ])
        let c = client(s)
        let r = try await c.reponsesCeremonie("c1")
        XCTAssertEqual(CeremoniesPersonnel.resumeReponses(r), "12 confirmée(s), 3 déclinée(s), 5 en attente, sur 20 invité(s)")
        XCTAssertEqual(CeremoniesPersonnel.pointsDAttention(r).count, 2)
        let l = try await c.listeCeremonie("c1")
        XCTAssertEqual(CeremoniesPersonnel.resumeListe(l), "1 élève(s) sur la liste (2 non listé(s))")
        XCTAssertEqual(CeremoniesPersonnel.nomComplet(l.lignes[0]), "Luc Martin")
    }

    func testControlesDeLaCreation() {
        let maintenant = ISO8601DateFormatter().date(from: "2027-01-01T00:00:00Z")!
        XCTAssertEqual(CeremoniesPersonnel.erreurCreation(titre: "  ", lieu: "", date: "28/06/2027", heure: "16:30", maintenant: maintenant), "Donne un titre à la cérémonie.")
        XCTAssertEqual(CeremoniesPersonnel.erreurCreation(titre: "Brevet", lieu: "", date: "2027-06-28", heure: "16:30", maintenant: maintenant), "Date (jj/mm/aaaa) ou heure (hh:mm) illisible.")
        XCTAssertEqual(CeremoniesPersonnel.erreurCreation(titre: "Brevet", lieu: "", date: "28/06/2027", heure: "25:00", maintenant: maintenant), "Date (jj/mm/aaaa) ou heure (hh:mm) illisible.")
        XCTAssertEqual(CeremoniesPersonnel.erreurCreation(titre: "Brevet", lieu: "", date: "28/06/2026", heure: "16:30", maintenant: maintenant), "La date de la cérémonie est déjà passée.")
        XCTAssertEqual(CeremoniesPersonnel.erreurCreation(titre: String(repeating: "a", count: 161), lieu: "", date: "28/06/2027", heure: "16:30", maintenant: maintenant), "Le titre et le lieu tiennent en 160 caractères.")
        XCTAssertNil(CeremoniesPersonnel.erreurCreation(titre: "Remise du brevet", lieu: "Gymnase", date: "28/06/2027", heure: "16:30", maintenant: maintenant))
        let corps = CeremoniesPersonnel.corpsCreation(titre: "  Remise du brevet ", lieu: "  ", date: "28/06/2027", heure: "9:05")
        XCTAssertEqual(corps?.titre, "Remise du brevet")
        XCTAssertNil(corps?.lieu)
        XCTAssertEqual(corps?.aLieuLe, "2027-06-28T07:05:00Z", "heure de Paris (été) vers UTC")
    }

    func testEnvoisAuServeurAvecClesDIdempotence() async throws {
        let s = FauxServeur(["POST /examens/ceremonies": (201, #"{"id":"c9"}"#), "POST /examens/ceremonies/c9/etat": (204, "")])
        let c = client(s)
        let corps = try XCTUnwrap(CeremoniesPersonnel.corpsCreation(titre: "Remise", lieu: "Gymnase", date: "28/06/2027", heure: "16:30"))
        let cree = try await c.creerCeremonie(corps, cle: CeremoniesPersonnel.intentionCreation(corps))
        XCTAssertEqual(cree.id, "c9")
        try await c.changerEtatCeremonie("c9", vers: "convoquee", cle: CeremoniesPersonnel.intentionEtat("c9", "convoquee"))
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["a_lieu_le"] as? String, "2027-06-28T14:30:00Z")
        let j1 = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: Any]
        XCTAssertEqual(j1["vers"] as? String, "convoquee")
        XCTAssertEqual(s.recues[1].entetes["Idempotency-Key"], "exa-ceremonie-etat:c9:convoquee")
    }
}
