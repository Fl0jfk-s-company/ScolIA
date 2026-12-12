import XCTest
@testable import ScolIACore

/// Orientation (socle 37, lot OR2) : miroir de `OrientationTest.kt`.
final class OrientationTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLaDirectionLeSecretariatEtLesEnseignants() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "orientation.plan_gerer", portee: "etablissement")]).contient(.orientation))
        XCTAssertTrue(Capacites.espace(me: me("administratif"), droits: [Droit(action: "orientation.catalogue_gerer", portee: "etablissement")]).contient(.orientation))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.orientation))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.orientation))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.orientation))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.orientation))
        XCTAssertEqual(Capacites.espace(me: me("direction"), droits: [Droit(action: "orientation.plan_gerer", portee: "etablissement")]).modules.last, .profil)
    }

    func testLaPlageEstALHeureDeParis() {
        XCTAssertEqual(Orientation.plage("2027-01-14T08:00:00Z", "2027-01-14T11:00:00Z"), "14/01/2027 de 09:00 à 12:00")
        XCTAssertEqual(Orientation.plage("2027-06-10T07:00:00Z", "2027-06-10T10:30:00Z"), "10/06/2027 de 09:00 à 12:30")
        XCTAssertTrue(Orientation.plage("2027-06-10T07:00:00Z", "2027-06-11T10:30:00Z").hasPrefix("du 10/06/2027 09:00"))
        XCTAssertEqual(Orientation.plage("pas une date", "x"), "pas une date")
    }

    func testLectureDesActivitesEtDesParticipants() throws {
        let d = ApiClient.decodeur
        let a = try d.decode(ActiviteOrientation.self, from: Data("""
        {"id":"a1","annee_id":"y","type_id":"t","type_libelle":"Forum","titre":"Forum des métiers","debut":"2027-01-14T08:00:00Z","fin":"2027-01-14T11:00:00Z","lieu":null,"capacite":null,"mode_public":"impose","etat":"publiee","inscrits":24,"en_attente":0,"version":3}
        """.utf8))
        XCTAssertEqual(a.titre, "Forum des métiers")
        XCTAssertEqual(a.inscrits, 24)
        let p = try d.decode([ParticipantOrientation].self, from: Data("""
        [{"eleve_id":"e1","nom":"Potter","prenom":"Harry","classe":"4B","inscription":"imposee","presence":"inconnue","source":null,"pointe_le":null},
         {"eleve_id":"e2","nom":"Granger","prenom":"Hermione","classe":null,"inscription":"attente","presence":"inconnue"}]
        """.utf8))
        XCTAssertEqual(p.count, 2)
        XCTAssertTrue(Orientation.peutPointer(a, p[0]))
        XCTAssertFalse(Orientation.peutPointer(a, p[1]))
        XCTAssertEqual(Orientation.avancement(p), "0 sur 1 pointés")
    }

    func testLibelles() {
        XCTAssertEqual(Orientation.libellePresence("excuse"), "Absent excusé")
        XCTAssertEqual(Orientation.libellePresence("inconnue"), "Non pointé")
        XCTAssertEqual(Orientation.libelleInscription("attente"), "Liste d'attente")
        XCTAssertEqual(Orientation.libelleEtat("publiee"), "À venir")
        XCTAssertEqual(Orientation.presences, ["present", "absent", "excuse"])
        XCTAssertNotEqual(Orientation.intention(activite: "a", eleve: "e", presence: "present"), Orientation.intention(activite: "a", eleve: "e", presence: "absent"))
    }
}
