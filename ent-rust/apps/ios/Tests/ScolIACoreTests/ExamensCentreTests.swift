import XCTest
@testable import ScolIACore

/// Centre d'examen mobile (socle 38, EX16) : miroir de `ExamensCentreTest.kt`.
final class ExamensCentreTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    let t1 = TemoinPossible(userId: "u1", label: "Martin Claire", role: "direction")
    let t2 = TemoinPossible(userId: "u2", label: "Durand Paul", role: "prof")

    private let suiviJson = #"""
    {"session_id":"s1","titre":"Bac 2027","du":"2027-06-15","au":"2027-06-20","candidats_exterieurs":4,"surveillants_convoques":12,"purgee":false,
     "epreuves":[
      {"epreuve_id":"p1","libelle":"Philosophie","debut":"2027-06-15T06:00:00Z","recu_le":"2027-06-14T14:30:00Z","coffre":"Coffre A","etape":"a_ouvrir","champ_futur":1},
      {"epreuve_id":"p2","libelle":"Histoire","debut":"2027-06-16T06:00:00Z","recu_le":"2027-06-14T14:30:00Z","coffre":null,"ouverte_le":"2027-06-16T05:45:00Z","scelles_intacts":false,"observation":"Scellé déchiré","etape":"a_remettre"},
      {"epreuve_id":"p3","libelle":"Maths","debut":"2027-06-17T06:00:00Z","etape":"a_recevoir"},
      {"epreuve_id":"p4","libelle":"SVT","debut":"2027-06-18T06:00:00Z","remis_le":"2027-06-18T11:00:00Z","nombre_copies":1,"etape":"terminee"}]}
    """#

    func corps(_ s: FauxServeur) -> String { String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? "" }

    func testLeSuiviSeDecodeEtOrdonneLaChaine() async throws {
        let s = FauxServeur([
            "GET /examens/tableau-de-bord": (200, #"{"lignes":[{"session_id":"s2","titre":"Brevet","nature":"interne","du":"2027-06-10","au":"2027-06-11"},{"session_id":"s1","titre":"Bac 2027","nature":"centre_national","du":"2027-06-15","au":"2027-06-20","problemes":["epreuve_sans_salle"]}]}"#),
            "GET /examens/centre/sessions/s1/suivi": (200, suiviJson),
        ])
        let c = client(s)
        let l = ExamensCentre.sessionsCentre(try await c.tableauBordExamens())
        XCTAssertEqual(l.map(\.sessionId), ["s1"])
        XCTAssertEqual(ExamensCentre.libelleSession(l[0]), "Bac 2027 · du 15/06/2027 au 20/06/2027")
        XCTAssertEqual(ExamensCentre.libelleProbleme("epreuve_sans_salle"), "Épreuve sans salle")
        let suivi = try await c.suiviCentreExamens("s1")
        XCTAssertEqual(suivi.epreuves.map { ExamensCentre.prochaineAction($0) }, ["ouverture", "bordereau", "reception", nil])
        XCTAssertEqual(ExamensCentre.libelleEtape("a_ouvrir"), "Enveloppes à ouvrir")
        XCTAssertEqual(ExamensCentre.traces(suivi.epreuves[0]), ["Sujets reçus le 14/06 à 16h30 (coffre : Coffre A)"])
        XCTAssertTrue(ExamensCentre.traces(suivi.epreuves[1])[1].contains("scellés non intacts (« Scellé déchiré »)"))
        XCTAssertEqual(ExamensCentre.traces(suivi.epreuves[3]), ["Copies remises le 18/06 à 13h00 : 1 copie"])
    }

    func testLaSaisieDeLHeureSeConvertitDeParisEnUtc() {
        XCTAssertEqual(ExamensCentre.instant(jour: "2027-06-14", heure: "14:30"), "2027-06-14T12:30:00Z")
        XCTAssertEqual(ExamensCentre.instant(jour: "2027-01-14", heure: "14h30"), "2027-01-14T13:30:00Z")
        XCTAssertNil(ExamensCentre.instant(jour: "2027-06-14", heure: "25:00"))
        XCTAssertNil(ExamensCentre.instant(jour: "2027-02-30", heure: "10:00"))
        XCTAssertNil(ExamensCentre.instant(jour: "demain", heure: "10:00"))
    }

    func testDeuxTemoinsDistinctsAuPlus() {
        let un = ExamensCentre.basculerTemoin([], t1)
        let deux = ExamensCentre.basculerTemoin(un, t2)
        XCTAssertEqual(deux.count, 2)
        XCTAssertEqual(ExamensCentre.basculerTemoin(deux, TemoinPossible(userId: "u3", label: "Autre")), deux)
        XCTAssertEqual(ExamensCentre.basculerTemoin(deux, t1), [t2])
    }

    func testLesProcesVerbauxRefusentLesSaisiesIncompletes() async throws {
        let i = "2027-06-14T12:30:00Z"
        XCTAssertNil(ExamensCentre.corpsReception(instant: i, coffre: "Coffre", temoins: [t1]))
        XCTAssertNil(ExamensCentre.corpsReception(instant: i, coffre: "Coffre", temoins: [t1, t1]))
        XCTAssertNil(ExamensCentre.corpsReception(instant: i, coffre: "  ", temoins: [t1, t2]))
        XCTAssertNil(ExamensCentre.corpsReception(instant: nil, coffre: "Coffre", temoins: [t1, t2]))
        XCTAssertNil(ExamensCentre.corpsReception(instant: i, coffre: String(repeating: "x", count: 81), temoins: [t1, t2]))
        let r = try XCTUnwrap(ExamensCentre.corpsReception(instant: i, coffre: " Coffre A ", temoins: [t1, t2]))
        XCTAssertEqual(r.coffre, "Coffre A")
        XCTAssertNil(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: false, observation: "", temoins: [t1, t2]))
        XCTAssertNil(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: true, observation: String(repeating: "x", count: 301), temoins: [t1, t2]))
        XCTAssertNil(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: true, observation: "", temoins: [t1]))
        XCTAssertNil(try XCTUnwrap(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: true, observation: "", temoins: [t1, t2])).observation)
        XCTAssertEqual(try XCTUnwrap(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: false, observation: " Déchiré ", temoins: [t1, t2])).observation, "Déchiré")
        XCTAssertNil(ExamensCentre.corpsBordereau(instant: i, copies: "abc", remisA: "Centre"))
        XCTAssertNil(ExamensCentre.corpsBordereau(instant: i, copies: "5001", remisA: "Centre"))
        XCTAssertNil(ExamensCentre.corpsBordereau(instant: i, copies: "10", remisA: " "))
        XCTAssertEqual(ExamensCentre.corpsBordereau(instant: i, copies: "0", remisA: "Centre")?.nombreCopies, 0)
        let s = FauxServeur(["POST /examens/centre/epreuves/p1/reception": (201, #"{"id":"x1"}"#)])
        _ = try await client(s).recevoirSujetsCentre("p1", r, cle: "k1")
        let envoye = corps(s)
        XCTAssertTrue(envoye.contains(#""temoin_1":"u1""#) && envoye.contains(#""temoin_2":"u2""#) && envoye.contains(#""coffre":"Coffre A""#) && envoye.contains(#""recu_le":"#))
    }

    func testLaRechercheDeTemoinEstBornee() async throws {
        XCTAssertEqual(ExamensCentre.recherche(" a\nb "), "a b")
        XCTAssertEqual(ExamensCentre.recherche(String(repeating: "x", count: 300)).count, 100)
        let s = FauxServeur(["GET /personnel/search?q=mar": (200, #"[{"user_id":"u1","label":"Martin Claire","role":"direction","autre":1}]"#)])
        let l = try await client(s).temoinsPossibles("mar")
        XCTAssertEqual(l.first?.label, "Martin Claire")
    }

    func testLeCentreSeMontreAuPersonnelQuiGereLesSessions() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "examens.session_gerer", portee: "etablissement")]).contient(.examensCentre))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "notes.lire", portee: "mes_classes")]).contient(.examensCentre))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.examensCentre))
        XCTAssertEqual(ExamensCentre.prefixeChemins, "/examens/centre/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let t = [t1, t2]
        let i = "2027-06-14T12:30:00Z"
        try await ContratModule.verifier("examens_centre", cas: [
            "tableau_bord": { _ = try await $0.tableauBordExamens() },
            "suivi": { _ = try await $0.suiviCentreExamens("s1") },
            "personnel_search": { _ = try await $0.temoinsPossibles("mar") },
            "reception": { _ = try await $0.recevoirSujetsCentre("p1", try XCTUnwrap(ExamensCentre.corpsReception(instant: i, coffre: "C", temoins: t)), cle: "k") },
            "ouverture": { _ = try await $0.ouvrirEnveloppesCentre("p1", try XCTUnwrap(ExamensCentre.corpsOuverture(instant: i, scellesIntacts: true, observation: "", temoins: t)), cle: "k") },
            "bordereau": { _ = try await $0.remettreCopiesCentre("p1", try XCTUnwrap(ExamensCentre.corpsBordereau(instant: i, copies: "3", remisA: "X")), cle: "k") },
        ])
    }
}
