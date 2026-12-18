import XCTest
@testable import ScolIACore

/// Internat côté famille (annoncer une absence) et côté surveillant (attendu de la nuit), socle 41, miroir de `InternatTest.kt`.
final class InternatTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testModulesSelonLeProfil() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.internatFamille))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.internatNuit))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.internatFamille))
        let surveillant = Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "internat.lire", portee: "etablissement")])
        XCTAssertTrue(surveillant.contient(.internatNuit))
        XCTAssertFalse(surveillant.contient(.internatFamille))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.internatNuit))
    }

    func testPlageDeNuits() {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "Europe/Paris")!
        let jour = cal.date(from: DateComponents(year: 2026, month: 6, day: 5, hour: 12))!
        XCTAssertEqual(Internat.plageNuits(aujourdhui: jour, decalage: 0, nuits: 1).du, "2026-06-05")
        let p = Internat.plageNuits(aujourdhui: jour, decalage: 1, nuits: 3)
        XCTAssertEqual(p.du, "2026-06-06")
        XCTAssertEqual(p.au, "2026-06-08")
        let q = Internat.plageNuits(aujourdhui: cal.date(from: DateComponents(year: 2026, month: 6, day: 28, hour: 12))!, decalage: 2, nuits: 2)
        XCTAssertEqual(q.du, "2026-06-30")
        XCTAssertEqual(q.au, "2026-07-01")
        XCTAssertEqual(Internat.plageNuits(aujourdhui: jour, decalage: -3, nuits: 0).au, "2026-06-05")
    }

    func testLectureOrdreEtLibelles() async throws {
        let json = """
        [{"id":"a1","eleve_id":"e1","du_nuit":"2026-06-05","au_nuit":"2026-06-05","mode":"annonce","statut":"annoncee","tardive":false,"opposition":false},
         {"id":"a2","eleve_id":"e1","du_nuit":"2026-06-10","au_nuit":"2026-06-12","mode":"annonce","statut":"refusee","tardive":true,"opposition":true,"motif_refus_texte":"Examen la veille"}]
        """
        let s = FauxServeur(["GET /internat/eleves/e1/absences": (200, json)])
        let l = Internat.ordonner(try await client(s).absencesInternat("e1"))
        XCTAssertEqual(l.map(\.id), ["a2", "a1"])
        XCTAssertEqual(Internat.periode(l[0].duNuit, l[0].auNuit), "Du 10/06/2026 au 12/06/2026")
        XCTAssertEqual(Internat.periode(l[1].duNuit, l[1].auNuit), "La nuit du 05/06/2026")
        XCTAssertEqual(Internat.libelleStatutAbsence("refusee"), "Refusée")
        XCTAssertEqual(Internat.libelleStatutAbsence("inconnu"), "inconnu")
        XCTAssertEqual(Internat.complements(l[0]), ["Annonce tardive : la vie scolaire décide.", "Un titulaire s'oppose : à régler avec l'établissement.", "Motif : Examen la veille"])
        XCTAssertTrue(Internat.active(l[1]))
        XCTAssertFalse(Internat.active(l[0]))
    }

    func testAnnonceEnvoyee() async throws {
        let reponse = #"{"id":"a9","eleve_id":"e1","du_nuit":"2026-06-06","au_nuit":"2026-06-07","mode":"annonce","statut":"annoncee"}"#
        let s = FauxServeur(["POST /internat/absences": (200, reponse)])
        let a = try await client(s).annoncerAbsenceInternat(AnnonceAbsenceInternat(eleveId: "e1", duNuit: "2026-06-06", auNuit: "2026-06-07"))
        XCTAssertEqual(a.id, "a9")
        XCTAssertEqual(a.statut, "annoncee")
    }

    func testAttenduDeLaNuit() async throws {
        let json = """
        {"nuit":"2026-06-05","calcule_le":"2026-06-05T19:00:00Z","lignes":[
          {"eleve_id":"e3","nom":"Petit","prenom":"Zoé","protege":false,"chambre_code":"12","lit_numero":2,"statut":"attendu"},
          {"eleve_id":"e1","nom":"Durand","prenom":"Anne","protege":false,"chambre_code":"12","lit_numero":1,"statut":"attendu"},
          {"eleve_id":"e2","nom":null,"prenom":null,"protege":true,"chambre_code":"03","lit_numero":null,"statut":"retire","motif_code":"examen"},
          {"eleve_id":"e4","nom":"Roux","prenom":"Max","protege":false,"statut":"non_attendu"}]}
        """
        let s = FauxServeur(["GET /internat/nuits/2026-06-05/attendu": (200, json)])
        let a = try await client(s).attenduNuit("2026-06-05")
        let l = Internat.ordonnerAttendu(a.lignes)
        XCTAssertEqual(l.map(\.eleveId), ["e2", "e1", "e3", "e4"])
        XCTAssertEqual(Internat.nomEleve(l[0]), "Élève protégé")
        XCTAssertEqual(Internat.nomEleve(l[1]), "Anne Durand")
        XCTAssertEqual(Internat.emplacement(l[2]), "Chambre 12 · lit 2")
        XCTAssertEqual(Internat.emplacement(l[3]), "Sans chambre")
        XCTAssertEqual(Internat.libelleStatutAttendu("retire"), "Retiré de l'attendu")
        XCTAssertEqual(Internat.resume(a.lignes), "2 élèves attendus, 1 retiré")
        XCTAssertEqual(Internat.resume(Array(a.lignes.prefix(1))), "1 élève attendu")
    }
}
