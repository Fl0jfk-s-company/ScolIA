import XCTest
@testable import ScolIACore

/// Ouverture au toucher d'une notification, miroir de `OuverturePushTest.kt`.
final class OuverturePushTests: XCTestCase {
    func testUnMessageOuvreLaMessagerieLeResteMesNotifications() {
        XCTAssertEqual(OuverturePush.module("messagerie").id, Module.messagerie.id)
        XCTAssertEqual(OuverturePush.module("fils_classe").id, Module.filsClasse.id)
        XCTAssertEqual(OuverturePush.module("notifications").id, Module.notifications.id)
        XCTAssertEqual(OuverturePush.module("n'importe quoi").id, Module.notifications.id)
        XCTAssertEqual(OuverturePush.module(nil).id, Module.notifications.id)
    }

    func testSansLaMessagerieOnRetombeSurMesNotificationsSansRienOnNeFaitRien() {
        XCTAssertEqual(OuverturePush.moduleDans("messagerie", [.messagerie, .notifications])?.id, Module.messagerie.id)
        XCTAssertEqual(OuverturePush.moduleDans("messagerie", [.notifications])?.id, Module.notifications.id)
        XCTAssertNil(OuverturePush.moduleDans("messagerie", []))
    }

    func testLaCibleSeLitSousLaCleScolia() {
        XCTAssertEqual(OuverturePush.cible(userInfo: ["aps": ["alert": "x"], "scolia": ["cible": "messagerie"]]), "messagerie")
        XCTAssertNil(OuverturePush.cible(userInfo: ["aps": ["alert": "x"]]))
        XCTAssertNil(OuverturePush.cible(userInfo: ["scolia": "pas un objet"]))
    }

    func testLeJetonEstEnHexadecimalMinuscule() {
        XCTAssertEqual(OuverturePush.jetonHex(Data([0x00, 0xAB, 0x0F, 0xFF])), "00ab0fff")
    }

    func testLeTexteAfficheEstNeutre() {
        let affiche = (OuverturePush.titre + " " + OuverturePush.texte).lowercased()
        for mot in ["note", "absence", "€", "retard", "élève", "facture"] { XCTAssertFalse(affiche.contains(mot), mot) }
    }
}
