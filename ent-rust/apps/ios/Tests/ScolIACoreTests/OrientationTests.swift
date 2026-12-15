import XCTest
@testable import ScolIACore

/// Orientation (socle 37) : miroir de `OrientationTest.kt`.
final class OrientationTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testVisibleDeLEleveEtDeLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "e1"), droits: []).contient(.orientation))
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.orientation))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.orientation))
    }

    func testDecodageEtSuitesCachees() throws {
        let json = """
        [{"id":"1","eleve_id":"e","motif":"Projet","etat":"tenu","suites_convenues":"À voir","suites_publiees":false,"points_abordes":null,"version":2}]
        """
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let l = try d.decode([EntretienOrientation].self, from: Data(json.utf8))
        XCTAssertEqual(Orientation.libelleEntretien(l[0].etat), "Tenu")
        XCTAssertNil(Orientation.suitesVisibles(l[0]))
        XCTAssertEqual(Orientation.libelleRencontre("proposee"), "Proposée : à confirmer")
        XCTAssertEqual(CheminsOrientation.rencontres("e 1"), "/orientation/eleves/e%201/rencontres")
    }

    func testReponseDeLaFamilleALaRencontre() async throws {
        let s = FauxServeur(["POST /orientation/rencontres/r%201/reponse": (204, "")])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        try await c.repondreRencontreOrientation("r 1", accepte: true, cle: "k1")
        try await c.repondreRencontreOrientation("r 1", accepte: false, motif: "  Absent ce jour-là  ", cle: "k2")
        XCTAssertEqual(s.recues.count, 2)
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["accepte"] as? Bool, true)
        let j1 = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [String: Any]
        XCTAssertEqual(j1["motif"] as? String, "Absent ce jour-là")
    }

    func testSeuleLaFamilleRepondAUneDateProposee() {
        let proposee = RencontreOrientation(id: "r", etat: "proposee")
        XCTAssertTrue(Orientation.repondable(proposee, profil: .famille))
        XCTAssertFalse(Orientation.repondable(proposee, profil: .eleve))
        XCTAssertFalse(Orientation.repondable(RencontreOrientation(id: "r", etat: "confirmee"), profil: .famille))
        XCTAssertFalse(Orientation.motifValide("   "))
        XCTAssertTrue(Orientation.motifValide("Indisponible"))
        XCTAssertFalse(Orientation.motifValide(String(repeating: "x", count: 501)))
    }

    func testCarnetLectureEtEcriture() async throws {
        let s = FauxServeur([
            "GET /orientation/carnet": (200, #"[{"id":"c1","annee_id":"a","nature":"reflexion","titre":"Mon projet","contenu":"Santé","formation_id":null,"activite_id":null,"visibilite":"partagee_equipe","version":1,"cree_le":"2026-12-01T10:00:00Z","modifie_le":"2026-12-01T10:00:00Z","commentaires":[{"id":"k1","auteur_user_id":"u","texte":"Bien vu","cree_le":"2026-12-02T10:00:00Z"}]}]"#),
            "GET /orientation/carnet?eleve_id=e%201": (200, "[]"),
            "POST /orientation/carnet": (201, #"{"id":"c2"}"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
        let l = try await c.carnetOrientation()
        XCTAssertEqual(Orientation.libelleVisibiliteCarnet(l[0].visibilite), "L'équipe éducative")
        XCTAssertEqual(l[0].commentaires.first?.texte, "Bien vu")
        let vide = try await c.carnetOrientation("e 1")
        XCTAssertTrue(vide.isEmpty)
        try await c.ecrireCarnetOrientation(NouvelleEntreeCarnet(nature: "interet", titre: "Métiers du soin", visibilite: "privee"), cle: "k9")
        let j = try JSONSerialization.jsonObject(with: s.recues.last!.corps!) as! [String: Any]
        XCTAssertEqual(j["visibilite"] as? String, "privee")
        XCTAssertFalse(Orientation.entreeValide(titre: "  ", contenu: ""))
        XCTAssertTrue(Orientation.entreeValide(titre: "Titre", contenu: ""))
        XCTAssertFalse(Orientation.entreeValide(titre: String(repeating: "x", count: 201), contenu: ""))
    }
}
