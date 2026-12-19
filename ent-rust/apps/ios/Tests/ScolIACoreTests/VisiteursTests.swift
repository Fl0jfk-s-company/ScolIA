import XCTest
@testable import ScolIACore

/// Accueil, registre des visiteurs (socle 14, lot AC7) : miroir de `VisiteursTest.kt`.
final class VisiteursTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLePersonnelQuiTientLeRegistre() {
        let accueil = Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.visiteurs", portee: "etablissement")])
        XCTAssertTrue(accueil.contient(.visiteurs))
        XCTAssertEqual(accueil.modules.last, .profil)
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.visiteurs))
        XCTAssertFalse(Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.visiteurs", portee: "mes_classes")]).contient(.visiteurs))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "accueil.registre", portee: "etablissement")]).contient(.visiteurs))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.visiteurs))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.visiteurs))
    }

    func testMemesBornesQueLeServeur() {
        XCTAssertNotNil(Visiteurs.erreurNom("  "))
        XCTAssertNil(Visiteurs.erreurNom("Nguyễn"))
        XCTAssertNil(Visiteurs.erreurNom(String(repeating: "x", count: 100)))
        XCTAssertNotNil(Visiteurs.erreurNom(String(repeating: "x", count: 101)))
        XCTAssertNotNil(Visiteurs.erreurPrenom(""))
        XCTAssertNil(Visiteurs.erreurOrganisme(""))
        XCTAssertNotNil(Visiteurs.erreurOrganisme(String(repeating: "o", count: 121)))
        XCTAssertNotNil(Visiteurs.erreurService(""))
        XCTAssertNil(Visiteurs.erreurService("Secrétariat"))
        XCTAssertNotNil(Visiteurs.erreurService(String(repeating: "s", count: 81)))
        XCTAssertNil(Visiteurs.erreurBadge(""))
        XCTAssertNil(Visiteurs.erreurBadge("V-12 b"))
        XCTAssertNotNil(Visiteurs.erreurBadge("é12"))
        XCTAssertNotNil(Visiteurs.erreurBadge(String(repeating: "1", count: 21)))
        XCTAssertEqual(Visiteurs.accompagnants(""), 0)
        XCTAssertEqual(Visiteurs.accompagnants(" 50 "), 50)
        XCTAssertNil(Visiteurs.accompagnants("51"))
        XCTAssertNil(Visiteurs.accompagnants("-1"))
        XCTAssertNil(Visiteurs.accompagnants("deux"))
    }

    func testCorpsEtIntention() throws {
        let c = Visiteurs.corps(nom: " Weasley ", prenom: "Arthur\t", organisme: "  ", motif: "rendez_vous", service: " Secrétariat ", badge: " ", pieceVue: true, accompagnants: "2")
        XCTAssertEqual(c, ArriveeVisiteurBody(nom: "Weasley", prenom: "Arthur", organisme: nil, motif: "rendez_vous", serviceVisite: "Secrétariat", badgeNumero: nil, pieceVerifiee: true, nbAccompagnants: 2))
        let o = try JSONSerialization.jsonObject(with: ApiClient.encodeur.encode(c)) as? [String: Any]
        XCTAssertEqual(Set(o?.keys.map { $0 } ?? []), ["nom", "prenom", "motif", "service_visite", "piece_verifiee", "nb_accompagnants"], "vides : non envoyés")
        XCTAssertEqual(Visiteurs.intention(c), Visiteurs.intention(Visiteurs.corps(nom: "Weasley", prenom: "Arthur", organisme: "", motif: "rendez_vous", service: "Secrétariat", badge: "", pieceVue: true, accompagnants: "2")))
        XCTAssertNotEqual(Visiteurs.intention(c), Visiteurs.intention(Visiteurs.corps(nom: "Weasley", prenom: "Arthur", organisme: "", motif: "parent", service: "Secrétariat", badge: "", pieceVue: true, accompagnants: "2")))
        XCTAssertNotEqual(Visiteurs.intentionDepart("a"), Visiteurs.intentionDepart("b"))
        XCTAssertTrue(Visiteurs.messageCoupure.contains("peut-être"))
    }

    func testAffichage() {
        let v = VisiteAccueil(id: "v1", nom: "Weasley", prenom: "Arthur", organisme: nil, motif: "parent", visiteUserId: nil, serviceVisite: "Direction", badgeNumero: "V-12", pieceVerifiee: true, nbAccompagnants: 2, arriveeLe: "2027-03-01T08:05:00Z", departLe: nil, anonymisee: false)
        XCTAssertEqual(Visiteurs.identite(v), "Arthur Weasley")
        XCTAssertEqual(Visiteurs.detail(v), "Parent · pour Direction · +2 accompagnants · badge V-12")
        let anonyme = VisiteAccueil(id: "v2", nom: nil, prenom: nil, organisme: nil, motif: "autre", visiteUserId: nil, serviceVisite: nil, badgeNumero: nil, pieceVerifiee: false, nbAccompagnants: 0, arriveeLe: "2027-03-01T08:05:00Z", departLe: nil, anonymisee: true)
        XCTAssertEqual(Visiteurs.identite(anonyme), "Visiteur anonymisé")
        XCTAssertEqual(Visiteurs.heure(v.arriveeLe, fuseau: TimeZone(identifier: "Europe/Paris")!), "09:05")
        XCTAssertEqual(Visiteurs.heure("2027-03-01T08:05:00.123456Z", fuseau: TimeZone(identifier: "UTC")!), "08:05")
        XCTAssertEqual(Visiteurs.heure("pas une date"), "pas une date")
        XCTAssertEqual(Visiteurs.libelleMotif("officiel"), "Visite officielle")
        XCTAssertEqual(Visiteurs.libelleMotif("inconnu"), "inconnu")
        XCTAssertEqual(Visiteurs.motifs.count, 9)
    }

    func testPresentsArriveeEtDepartAppellentLesBonnesRoutes() async throws {
        let visite = #"{"id":"v1","nom":"Weasley","prenom":"Arthur","organisme":null,"motif":"parent","visite_user_id":null,"service_visite":"Direction","badge_numero":null,"piece_verifiee":true,"nb_accompagnants":0,"arrivee_le":"2027-03-01T08:05:00Z","depart_le":null,"anonymisee":false}"#
        let parti = visite.replacingOccurrences(of: #""depart_le":null"#, with: #""depart_le":"2027-03-01T09:00:00Z""#)
        let s = FauxServeur([
            "GET /accueil/visites/presents": (200, #"{"produite_le":"2027-03-01T08:10:00Z","personnes":1,"visites":[\#(visite)],"depart_non_enregistre":[]}"#),
            "POST /accueil/visites": (201, visite),
            "POST /accueil/visites/v%2F1/depart": (200, parti),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)", nouvelleCle: { "cle-1" })
        let p = try await c.visiteursPresents()
        XCTAssertEqual(p.personnes, 1)
        XCTAssertEqual(p.visites?.first?.id, "v1")
        let a = try await c.enregistrerArrivee(Visiteurs.corps(nom: "Weasley", prenom: "Arthur", organisme: "", motif: "parent", service: "Direction", badge: "", pieceVue: true, accompagnants: ""))
        XCTAssertEqual(a.id, "v1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "cle-1")
        let d = try await c.enregistrerDepart("v/1")
        XCTAssertEqual(d.departLe, "2027-03-01T09:00:00Z")
        XCTAssertEqual(s.recues.last.flatMap { $0.corps.flatMap { String(data: $0, encoding: .utf8) } }, "{}")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("visiteurs", cas: [
            "arrivee": { _ = try await $0.enregistrerArrivee(Visiteurs.corps(nom: "Weasley", prenom: "Arthur", organisme: "", motif: "parent", service: "Direction", badge: "", pieceVue: true, accompagnants: "")) },
            "presents": { _ = try await $0.visiteursPresents() },
            "depart": { _ = try await $0.enregistrerDepart("v1") },
        ])
    }
}
