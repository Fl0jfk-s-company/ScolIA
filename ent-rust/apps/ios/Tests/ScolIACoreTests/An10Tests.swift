import XCTest
@testable import ScolIACore

/// Lot AN10 : mes invitations et note de service (miroir de `An10Test.kt`).
final class An10Tests: XCTestCase {
    private func me(_ role: String) -> Me {
        Me(userId: "u", email: "x@y.fr", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    private func invitation() -> InvitationRecue {
        InvitationRecue(id: "i", evenementId: "ev", titre: "Portes ouvertes", debut: "2027-03-06T09:00:00Z", lieu: nil, message: nil,
                        etat: "invite", accompagnants: 0, accompagnantsMax: 2, repondreAvant: nil, close: false)
    }

    func testVisibilite() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.mesInvitations))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: []).contient(.noteService))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "annonces.publier", portee: "etablissement")]).contient(.noteService))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "annonces.publier", portee: "mes_classes")]).contient(.noteService))
    }

    func testReponse() {
        let i = invitation()
        XCTAssertEqual(MesInvitations.moment(i.debut), "06/03/2027 à 10:00")
        XCTAssertEqual(MesInvitations.reponse(i, vient: true, accompagnants: 5).accompagnants, 2)
        XCTAssertEqual(MesInvitations.reponse(i, vient: false, accompagnants: 2).accompagnants, 0)
    }

    func testNoteDeService() {
        XCTAssertEqual(NoteService.basculer(["direction"], "etablissement"), ["etablissement"])
        XCTAssertEqual(NoteService.basculer(["etablissement"], "direction"), ["direction"])
        XCTAssertEqual(NoteService.erreur(titre: "t", corps: "c", choix: []), "Choisissez au moins un public.")
        XCTAssertNil(NoteService.erreur(titre: "t", corps: "c", choix: ["direction"]))
    }
}
