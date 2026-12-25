import Foundation
import XCTest
@testable import ScolIACore
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Messagerie entre collègues, miroir de `ColleguesTest.kt`. Le JSON reprend les structures sérialisées par
/// `ent-db/src/msg_col.rs` (écrit à la main : pas encore de fixtures dorées `contrat/mobile/messagerie_collegues/`).
final class ColleguesTests: XCTestCase {
    func me(_ role: String, eleveId: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleveId, passkeyCount: 1, portee: "complete")
    }

    let conv = #"{"id":"c1","nature":"salon","nom":"Salle des profs","description":"","visibilite":"tous","role_reserve":null,"general":true,"dernier_message_le":"2026-12-24T09:05:00.123456Z","dernier_extrait":"Bonjour","non_lus":2,"avis":"rien","membre":false,"gerant":false}"#
    let piece = #"{"id":"p1","message_id":"m1","nom":"plan.pdf","mime":"application/pdf","taille":2048,"etat":"en_quarantaine"}"#
    var message: String {
        #"{"id":"m1","auteur_user_id":"u2","auteur_nom":"Mme Martin","corps":"Bonjour","reponse_a":null,"cree_le":"2026-12-24T09:05:00Z","modifie_le":null,"retire":false,"de_moi":false,"pieces":["# + piece + "]}"
    }

    func client(_ routes: [String: (Int, String)]) -> (ApiClient, FauxServeur) {
        let s = FauxServeur(routes)
        return (ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-contrat" }), s)
    }

    func corps(_ r: RequeteHttp) throws -> NSDictionary {
        try XCTUnwrap(try JSONSerialization.jsonObject(with: XCTUnwrap(r.corps)) as? NSDictionary)
    }

    func testModulePourLePersonnelSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: []).contient(.collegues))
        XCTAssertTrue(Capacites.espace(me: me("role_invente"), droits: []).contient(.collegues))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.collegues))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleveId: "x1"), droits: []).contient(.collegues))
    }

    func testLecturesDecodeesEtBonnesRoutes() async throws {
        let base = "GET /messagerie/collegues"
        let (c, s) = client([
            "\(base)/annuaire": (200, #"[{"user_id":"u2","nom":"Mme Martin","role":"prof"}]"#),
            "\(base)/conversations": (200, "[\(conv)]"),
            "\(base)/conversations/c1": (200, #"{"conversation":"# + conv + #","membres":[{"user_id":"u2","nom":"Mme Martin","role":"prof","gerant":true,"lu_le":"2026-12-24T09:00:00Z"}],"peut_gerer":false}"#),
            "\(base)/conversations/c1/messages?limite=50": (200, "[\(message)]"),
            "\(base)/conversations/c1/messages?limite=50&avant=m1": (200, "[]"),
        ])
        let annuaire = try await c.colAnnuaire()
        XCTAssertEqual(annuaire.first?.nom, "Mme Martin")
        let liste = try await c.colConversations()
        XCTAssertEqual(liste.first?.nonLus, 2)
        let detail = try await c.colDetail("c1")
        XCTAssertEqual(detail.membres.first?.gerant, true)
        let messages = try await c.colMessages("c1")
        XCTAssertEqual(messages.first?.auteurNom, "Mme Martin")
        XCTAssertEqual(Collegues.libelleEtatPiece(try XCTUnwrap(messages.first?.pieces.first).etat), "En cours d'analyse")
        let anciens = try await c.colMessages("c1", avant: "m1")
        XCTAssertTrue(anciens.isEmpty)
        XCTAssertNil(s.recues.first?.entetes["Idempotency-Key"])
    }

    func testEcrituresCorpsEtRoutes() async throws {
        let base = "/messagerie/collegues"
        let (c, s) = client([
            "POST \(base)/directes": (200, conv),
            "POST \(base)/salons": (201, conv),
            "POST \(base)/conversations/c1/messages": (201, #"{"id":"m9"}"#),
            "POST \(base)/conversations/c1/lu": (204, ""),
            "PUT \(base)/conversations/c1/avis": (204, ""),
            "DELETE \(base)/conversations/c1/membres/u": (204, ""),
            "PUT \(base)/messages/m1": (204, ""),
            "DELETE \(base)/messages/m1": (204, ""),
            "POST \(base)/messages/m1/pieces": (201, piece),
        ])
        _ = try await c.colOuvrirDirecte("u2")
        _ = try await c.colCreerSalon(Collegues.corpsSalon(nom: " Projet ", description: "", visibilite: "role", monRole: "prof", membres: ["b", "a"]))
        let cree = try await c.colEcrire("c1", ColNouveauMessage(id: "m9", corps: "Salut", avecPieces: true), cle: "k1")
        XCTAssertEqual(cree.id, "m9")
        try await c.colMarquerLu("c1", messageId: "m1")
        try await c.colReglerAvis("c1", avis: "tout")
        try await c.colRetirerMembre("c1", userId: "u")
        try await c.colCorriger("m1", corps: " corrigé ")
        try await c.colRetirer("m1")
        _ = try await c.colJoindre("m1", nom: "plan.pdf", mime: "application/pdf", octets: Data("%PDF".utf8))
        XCTAssertEqual(try corps(s.recues[0]), ["user_id": "u2"] as NSDictionary)
        XCTAssertEqual(try corps(s.recues[1]), ["nom": "Projet", "description": "", "visibilite": "role", "role_reserve": "prof", "membres": ["a", "b"]] as NSDictionary)
        XCTAssertEqual(try corps(s.recues[2]), ["id": "m9", "corps": "Salut", "avec_pieces": true] as NSDictionary)
        XCTAssertEqual(s.recues[2].entetes["Idempotency-Key"], "k1")
        XCTAssertEqual(try corps(s.recues[3]), ["message_id": "m1"] as NSDictionary)
        XCTAssertEqual(try corps(s.recues[6]), ["corps": "corrigé"] as NSDictionary)
        XCTAssertEqual(try corps(s.recues[8]), ["nom": "plan.pdf", "mime": "application/pdf", "contenu_base64": "JVBERg=="] as NSDictionary)
        XCTAssertTrue(s.recues.allSatisfy { $0.entetes["Idempotency-Key"] != nil })
    }

    func testSaisiesEtLibelles() throws {
        XCTAssertNotNil(Collegues.erreurMessage("  ", avecPiece: false))
        XCTAssertNil(Collegues.erreurMessage("", avecPiece: true))
        XCTAssertNotNil(Collegues.erreurSalon(nom: " ", description: ""))
        XCTAssertNil(Collegues.corpsSalon(nom: "n", description: "", visibilite: "prive", monRole: "prof", membres: []).roleReserve)
        XCTAssertEqual(Collegues.quand("2026-12-24T09:05:00.123456Z", fuseau: try XCTUnwrap(TimeZone(identifier: "UTC"))), "24/12 09:05")
        XCTAssertEqual(Collegues.quand("illisible"), "illisible")
        XCTAssertNil(Collegues.libelleNonLus(0))
        XCTAssertEqual(Collegues.libelleTaille(2048), "2 Ko")
    }

    func testFusionDeLaDernierePage() {
        func m(_ id: String, _ corps: String? = nil) -> ColMessage { ColMessage(id: id, auteurUserId: "u", auteurNom: "n", corps: corps ?? id) }
        let affiches = [m("a"), m("b"), m("c")]
        let f = Collegues.fusionner(affiches, [m("b"), m("c", "corrigé"), m("d")], page: 3)
        XCTAssertEqual(f.map(\.id), ["a", "b", "c", "d"])
        XCTAssertEqual(f[2].corps, "corrigé")
        XCTAssertEqual(Collegues.fusionner(affiches, [m("x"), m("y"), m("z")], page: 3).map(\.id), ["x", "y", "z"])
    }
}
