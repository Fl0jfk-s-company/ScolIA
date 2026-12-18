import XCTest
@testable import ScolIACore

/// Matériel (socle 44, lot M6) : miroir de `MaterielTest.kt`.
final class MaterielTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLePersonnelQuiPeutSignaler() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "agenda.lieux.lire", portee: "etablissement")])
        XCTAssertTrue(prof.contient(.materiel))
        XCTAssertEqual(prof.modules.last, .profil)
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.materiel))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "agenda.lieux.lire", portee: "mes_classes")]).contient(.materiel))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.materiel))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.materiel))
    }

    func testLectureDuCodeDeLEtiquette() {
        XCTAssertEqual(Materiel.etiquetteDuCode("MAT:INF-014"), "INF-014")
        XCTAssertEqual(Materiel.etiquetteDuCode("  MAT: INF-014 \n"), "INF-014")
        XCTAssertNil(Materiel.etiquetteDuCode("https://lpnb.scolia.fr/rejoindre?invitation=abcdefgh"))
        XCTAssertNil(Materiel.etiquetteDuCode("INF-014"))
        XCTAssertNil(Materiel.etiquetteDuCode("MAT:"))
        XCTAssertNil(Materiel.etiquetteDuCode("MAT:" + String(repeating: "x", count: 61)))
        XCTAssertNil(Materiel.etiquetteDuCode("MAT:a\u{07}b"))
        XCTAssertEqual(Materiel.etiquetteSaisie(" INF-014 "), "INF-014")
        XCTAssertNil(Materiel.etiquetteSaisie("  "))
    }

    func testMemesBornesQueLeServeur() {
        XCTAssertNotNil(Materiel.erreurDescription("  "))
        XCTAssertNil(Materiel.erreurDescription("L'image reste noire"))
        XCTAssertNil(Materiel.erreurDescription(String(repeating: "x", count: 1000)))
        XCTAssertNotNil(Materiel.erreurDescription(String(repeating: "x", count: 1001)))
        XCTAssertNotNil(Materiel.erreurLieu(""))
        XCTAssertNil(Materiel.erreurLieu("Salle B12"))
    }

    func testCorpsIntentionEtLibelles() throws {
        let c = Materiel.corpsBien(bienId: "b1", nature: "panne", urgence: "haute", description: " Écran\tnoir ")
        XCTAssertEqual(c, SignalementMaterielBody(bienId: "b1", lieuLibelle: nil, nature: "panne", urgence: "haute", description: "Écran noir"))
        let o = try JSONSerialization.jsonObject(with: ApiClient.encodeur.encode(c)) as? [String: Any]
        XCTAssertEqual(Set(o?.keys.map { $0 } ?? []), ["bien_id", "nature", "urgence", "description"], "lieu absent : non envoyé")
        XCTAssertEqual(Materiel.intention(c), Materiel.intention(Materiel.corpsBien(bienId: "b1", nature: "panne", urgence: "haute", description: "Écran noir")))
        XCTAssertNotEqual(Materiel.intention(c), Materiel.intention(Materiel.corpsBien(bienId: "b1", nature: "panne", urgence: "basse", description: "Écran noir")))
        let l = Materiel.corpsLieu(lieu: " Salle B12 ", nature: "securite", urgence: "normale", description: "Fuite")
        XCTAssertEqual(l.lieuLibelle, "Salle B12")
        XCTAssertNil(l.bienId)
        XCTAssertEqual(Materiel.libelleUrgence("haute"), "Urgente")
        XCTAssertEqual(Materiel.libelleEtatDemande("resolue"), "Résolue")
        XCTAssertEqual(Materiel.libelleEtatDemande("inconnu"), "inconnu")
        XCTAssertTrue(Materiel.messageCoupure.contains("peut-être"))
    }

    func testScanEtSignalementAppellentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "GET /materiel/biens/scan?etiquette=INF%2F014": (200, #"{"id":"b1","etiquette":"INF/014","categorie":"audiovisuel","libelle":"Vidéoprojecteur","numero_serie":null,"acquis_le":null,"lieu_libelle":"B12","etat":"en_service","version":1,"reservable":false,"prete":false}"#),
            "POST /materiel/interventions": (201, #"{"id":"i1","bien_id":"b1","lieu_libelle":null,"nature":"panne","urgence":"haute","description":"x","etat":"ouverte","version":1,"cree_le":"2027-03-01T08:00:00Z","mienne":true}"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)", nouvelleCle: { "cle-1" })
        let b = try await c.bienParEtiquette("INF/014")
        XCTAssertEqual(b.id, "b1")
        let d = try await c.signalerMateriel(Materiel.corpsBien(bienId: "b1", nature: "panne", urgence: "haute", description: "x"))
        XCTAssertEqual(d.etat, "ouverte")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "cle-1")
    }
}
