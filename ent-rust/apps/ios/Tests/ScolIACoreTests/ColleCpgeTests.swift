import XCTest
@testable import ScolIACore

/// Mes colles, côté colleur de CPGE (socle 51, PBA4 mobile), miroir de `ColleCpgeTest.kt`.
final class ColleCpgeTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let colles = """
    [{"id":"c2","trinome_id":"t1","matiere_id":"m1","matiere_libelle":"Mathématiques","colleur_agent_id":"a1","creneau_debut":"2027-03-10T15:00:00Z","duree_minutes":60,"salle_id":null,"etat":"prevue"},
     {"id":"c1","trinome_id":"t1","matiere_id":"m1","colleur_agent_id":"a1","creneau_debut":"2027-03-10T07:30:00Z","duree_minutes":90,"salle_id":"s1","etat":"faite"}]
    """

    func testModulePourLeColleurOuLaCoordination() {
        let colleur = [Droit(action: "cpge.colles", portee: "etablissement")]
        let coordination = [Droit(action: "postbac.cpge", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: colleur).contient(.colles))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: coordination).contient(.colles))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.colles))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: colleur).contient(.colles))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: colleur).contient(.colles))
    }

    func testCollesDuJourDansLOrdre() async throws {
        let s = FauxServeur(["GET /postbac/cpge/colles": (200, colles)])
        let l = ColleCpge.ordonner(try await client(s).mesCollesDuJour())
        XCTAssertEqual(l.map(\.id), ["c1", "c2"])
        XCTAssertEqual(ColleCpge.titre(l[0]), "Colle · 08:30")
        XCTAssertEqual(ColleCpge.titre(l[1]), "Mathématiques · 16:00")
        XCTAssertEqual(ColleCpge.detail(l[0]), "1 h 30 · Faite")
        XCTAssertEqual(ColleCpge.detail(l[1]), "1 h · À faire")
    }

    func testNotesCourantesEtLibelles() async throws {
        let s = FauxServeur([
            "GET /postbac/cpge/colles/c1/membres": (200, #"[{"id":"e1","libelle":"Luc Martin"},{"id":"e2","libelle":"Zoé Durand"},{"id":"e3","libelle":"Ana Roy"}]"#),
            "GET /postbac/cpge/colles/c1/notes": (200, """
            [{"eleve_id":"e1","version":1,"absent":false,"note":11.0,"appreciation":null},
             {"eleve_id":"e1","version":2,"absent":false,"note":14.5,"appreciation":"Bien"},
             {"eleve_id":"e2","version":1,"absent":true,"note":null,"appreciation":null}]
            """),
        ])
        let c = client(s)
        let m = try await c.membresColle("c1")
        let n = try await c.notesColle("c1")
        XCTAssertEqual(m.map(\.libelle), ["Luc Martin", "Zoé Durand", "Ana Roy"])
        XCTAssertEqual(ColleCpge.libelleNote(ColleCpge.noteCourante("e1", n)), "14,5/20")
        XCTAssertEqual(ColleCpge.libelleNote(ColleCpge.noteCourante("e2", n)), "Absent")
        XCTAssertEqual(ColleCpge.libelleNote(ColleCpge.noteCourante("e3", n)), "Pas encore noté")
        XCTAssertEqual(ColleCpge.libelleNote(NoteColle(eleveId: "e", version: 1, note: 12)), "12/20")
    }

    func testSaisieEtCorps() {
        XCTAssertEqual(ColleCpge.lireNote(" 14,5 "), 14.5)
        XCTAssertNil(ColleCpge.lireNote("abc"))
        XCTAssertNil(ColleCpge.erreurSaisie("14", absent: false, appreciation: ""))
        XCTAssertNil(ColleCpge.erreurSaisie("", absent: true, appreciation: ""))
        XCTAssertEqual(ColleCpge.erreurSaisie("  ", absent: false, appreciation: ""), "Saisis une note ou marque l'élève absent.")
        XCTAssertEqual(ColleCpge.erreurSaisie("x", absent: false, appreciation: ""), "La note doit être un nombre.")
        XCTAssertEqual(ColleCpge.erreurSaisie("21", absent: false, appreciation: ""), "La note est comprise entre 0 et 20.")
        XCTAssertEqual(ColleCpge.erreurSaisie("-1", absent: false, appreciation: ""), "La note est comprise entre 0 et 20.")
        XCTAssertEqual(ColleCpge.erreurSaisie("10", absent: false, appreciation: String(repeating: "x", count: 601)), "L'appréciation est trop longue.")
        let b = ColleCpge.corps(eleveId: "e1", texte: "14,5", absent: false, appreciation: "  Bien  ")
        XCTAssertEqual(b, NoteColleBody(eleveId: "e1", note: 14.5, absent: false, appreciation: "Bien"))
        XCTAssertEqual(ColleCpge.corps(eleveId: "e1", texte: "12", absent: true, appreciation: " "), NoteColleBody(eleveId: "e1", note: nil, absent: true, appreciation: nil))
    }

    func testEnvoiDeLaNote() async throws {
        let s = FauxServeur(["POST /postbac/cpge/colles/c1/notes": (200, "3")])
        let v = try await client(s).noterColle("c1", ColleCpge.corps(eleveId: "e1", texte: "15", absent: false, appreciation: ""), cle: "k1")
        XCTAssertEqual(v, 3)
        XCTAssertEqual(s.recues.count, 1)
        let corps = String(data: s.recues[0].corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains("\"eleve_id\":\"e1\""))
    }

    func testRefusDuServeurRemonte() async {
        let s = FauxServeur(["GET /postbac/cpge/colles": (403, "interdit")])
        do { _ = try await client(s).mesCollesDuJour(); XCTFail("un refus doit remonter") } catch { XCTAssertTrue(true) }
    }
}
