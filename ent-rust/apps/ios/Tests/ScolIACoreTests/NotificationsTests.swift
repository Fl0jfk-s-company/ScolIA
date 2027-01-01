import XCTest
@testable import ScolIACore

/// Préférences de notification (socle 8, D0), miroir de `NotificationsTest.kt`.
final class NotificationsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil, portee: String = "complete") -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: portee)
    }

    let paris = TimeZone(identifier: "Europe/Paris")!

    func testModulePourTousLesProfilsAvantMonCompte() {
        for m in [me("parent"), me("eleve", eleve: "el1"), me("prof")] {
            let e = Capacites.espace(me: m, droits: [])
            XCTAssertTrue(e.contient(.notifications), m.role)
            // Le personnel a aussi « Mon repas au self » juste avant « Mon compte ».
            if m.role == "prof" {
                XCTAssertEqual(Array(e.modules.suffix(5)), [.notifications, .monRepas, .signalerDanger, .signalementHarcelement, .profil])
            } else if m.role == "parent" {
                // La famille a aussi « Mes démarches » juste avant « Mon compte ».
                XCTAssertEqual(Array(e.modules.suffix(5)), [.notifications, .consultationsDossier, .signalementHarcelement, .demarches, .profil])
            } else {
                XCTAssertEqual(Array(e.modules.suffix(4)), [.notifications, .consultationsDossier, .signalementHarcelement, .profil])
            }
        }
        XCTAssertFalse(Capacites.espace(me: me("prof", portee: "enrolement"), droits: []).contient(.notifications))
    }

    func testDecodeLesReglagesEtLesEnvois() async throws {
        let s = FauxServeur([
            "GET /notifications/preferences": (200, #"{"email":true,"sms":false,"push":true,"resume":"quotidien","calme_debut":1320,"calme_fin":420,"champ_futur":1}"#),
            "GET /notifications/envois": (200, #"[{"id":"n1","canal":"push","kind":"annonce","titre":"Sortie","statut":"envoye","motif":null,"source_type":"annonce","source_id":"a1","planifie_pour":"2026-12-10T17:00:00Z","traite_le":"2026-12-10T17:01:00Z"}]"#),
        ])
        let p = try await client(s).mesPreferencesNotif()
        XCTAssertEqual(p, PreferencesNotif(email: true, sms: false, push: true, resume: "quotidien", calmeDebut: 1320, calmeFin: 420))
        XCTAssertEqual(Notifications.heure(p.calmeDebut!), "22:00")
        XCTAssertEqual(Notifications.heure(p.calmeFin!), "07:00")
        let e = try await client(s).mesEnvoisNotif()
        XCTAssertEqual(Notifications.libelleEnvoi(e[0], fuseau: paris), "Notification sur le téléphone · Envoyé · 10/12/2026 à 18h01")
    }

    func testSaisieDesHeures() {
        XCTAssertEqual(Notifications.minutes("22:00"), 1320)
        XCTAssertEqual(Notifications.minutes(" 22h30 "), 1350)
        XCTAssertEqual(Notifications.minutes("7:00"), 420)
        XCTAssertNil(Notifications.minutes("7:5"))
        XCTAssertNil(Notifications.minutes("24:00"))
        XCTAssertNil(Notifications.minutes("12:60"))
        XCTAssertNil(Notifications.minutes("abc"))
    }

    func testHeuresCalmesCommeLeServeur() {
        XCTAssertNil(Notifications.erreurCalme(debut: "", fin: ""))
        XCTAssertNil(Notifications.erreurCalme(debut: "22:00", fin: "07:00"))
        XCTAssertNotNil(Notifications.erreurCalme(debut: "22:00", fin: ""))
        XCTAssertNotNil(Notifications.erreurCalme(debut: "", fin: "07:00"))
        XCTAssertNotNil(Notifications.erreurCalme(debut: "22:00", fin: "22:00"))
        XCTAssertNotNil(Notifications.erreurCalme(debut: "25:00", fin: "07:00"))
        XCTAssertTrue(Notifications.resumeSansEffet(PreferencesNotif(email: false, sms: true, push: false, resume: "quotidien")))
        XCTAssertFalse(Notifications.resumeSansEffet(PreferencesNotif(email: false, sms: false, push: true, resume: "quotidien")))
    }

    func testEnregistrerEnvoieLeCorpsEnPutAvecLaCle() async throws {
        let s = FauxServeur(["PUT /notifications/preferences": (200, #"{"email":true,"sms":true,"push":false,"resume":"immediat","calme_debut":1320,"calme_fin":420}"#)])
        let corps = Notifications.corps(email: true, sms: true, push: false, resume: "immediat", debut: "22:00", fin: "07:00")
        let r = try await client(s).definirPreferencesNotif(corps, cle: "k1")
        XCTAssertEqual(r, corps)
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(Set(j.keys), ["email", "sms", "push", "resume", "calme_debut", "calme_fin"])
        XCTAssertEqual(j["calme_debut"] as? Int, 1320)
        let sans = try ApiClient.encodeur.encode(Notifications.corps(email: true, sms: false, push: true, resume: "immediat", debut: "", fin: ""))
        let k = try XCTUnwrap(JSONSerialization.jsonObject(with: sans) as? [String: Any])
        XCTAssertEqual(Set(k.keys), ["email", "sms", "push", "resume"])
        XCTAssertEqual(Notifications.intention(corps), Notifications.intention(Notifications.corps(email: true, sms: true, push: false, resume: "immediat", debut: "22:00", fin: "07:00")))
    }
}
