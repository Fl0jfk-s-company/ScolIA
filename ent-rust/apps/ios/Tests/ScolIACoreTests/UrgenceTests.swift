import XCTest
@testable import ScolIACore

/// « Alerte d'urgence » (socle 8, N10) : miroir d'`UrgenceTest.kt`.
final class UrgenceTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    let alerte = #"{"id":"u1","modele":"confinement","exercice":false,"texte":"ALERTE","statut":"en_cours","suite_de":null,"declenche_le":"2026-12-26T10:00:00Z","clos_le":null,"audience":{"personnels":12,"familles":480,"exclus":2,"non_joignables":5},"remise_simulee":true}"#

    func testLesDeuxGestesEmettentLesBonnesRequetes() async throws {
        let s = FauxServeur([
            "POST /notifications/urgence/preparer": (200, #"{"preparation_id":"p1","modele":"confinement","texte":"EXERCICE — ALERTE","exercice":true,"audience":{"personnels":12,"familles":0,"exclus":0,"non_joignables":0},"remise_simulee":true,"expire_le":"2026-12-26T10:03:00Z"}"#),
            "POST /notifications/urgence/declencher": (200, alerte),
            "POST /notifications/urgence/u1/accuser": (204, ""),
        ])
        let c = client(s)
        let ap = try await c.urgencePreparer(modele: "confinement", exercice: true, avecFamilles: false, phrase: "  Rendez-vous au gymnase.  ")
        XCTAssertTrue(ap.remiseSimulee && ap.exercice)
        let corps = String(decoding: s.recues.last!.corps ?? Data(), as: UTF8.self)
        XCTAssertTrue(corps.contains("\"modele\":\"confinement\"") && corps.contains("\"exercice\":true"))
        XCTAssertTrue(corps.contains("\"phrase\":\"Rendez-vous au gymnase.\""))
        XCTAssertFalse(corps.contains("suite_de"))
        let u = try await c.urgenceDeclencher(ap.preparationId, cle: "k1")
        XCTAssertEqual("u1", u.id)
        XCTAssertTrue(String(decoding: s.recues.last!.corps ?? Data(), as: UTF8.self).contains("\"preparation_id\":\"p1\""))
        try await c.accuserAlerteUrgence("u1", cle: "k2")
        // Une suite se rattache à l'alerte ; une phrase vide n'est pas envoyée.
        _ = try await c.urgencePreparer(modele: Urgence.modeleFin, exercice: false, phrase: "   ", suiteDe: "u1")
        let suite = String(decoding: s.recues.last!.corps ?? Data(), as: UTF8.self)
        XCTAssertTrue(suite.contains("\"suite_de\":\"u1\""))
        XCTAssertFalse(suite.contains("phrase"))
    }

    func testLaConfirmationApresEnvoiNePorteQueLaPreuve() async throws {
        let s = FauxServeur(["POST /notifications/urgence/u1/confirmer": (204, "")])
        try await client(s).urgenceConfirmer("u1", preuve: "preuve-passkey:abc")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues.first?.corps)) as? [String: String])
        XCTAssertEqual(j, ["confirmation": "preuve-passkey:abc"])
        XCTAssertEqual("Non confirmé : l'alerte est bien partie.", Urgence.nonConfirmee)
    }

    func testReglesDEcran() {
        let r = AudienceUrgence(personnels: 12, familles: 480, exclus: 2, nonJoignables: 5)
        XCTAssertEqual("12 personnels, 480 familles ; 2 personnes exclues par une mesure de protection (contact individuel à décider) ; 5 personnes sans moyen de les joindre.", Urgence.resumeAudience(r))
        XCTAssertEqual("1 personnel.", Urgence.resumeAudience(AudienceUrgence(personnels: 1, familles: 0, exclus: 0, nonJoignables: 0)))
        XCTAssertEqual("9 sur 12 (75 %)", Urgence.taux(TauxUrgence(total: 12, accuses: 9)))
        XCTAssertEqual("Aucun", Urgence.taux(TauxUrgence(total: 0, accuses: 0)))
        XCTAssertEqual("EXERCICE", Urgence.badge(true))
        XCTAssertNil(Urgence.badge(false))
        XCTAssertTrue(Urgence.phraseValide(String(repeating: "a", count: 200)))
        XCTAssertFalse(Urgence.phraseValide(String(repeating: "a", count: 201)))
        XCTAssertTrue(Urgence.phraseRequise(Urgence.modelePoint))
        XCTAssertFalse(Urgence.phraseRequise(Urgence.modeleFin))
        XCTAssertEqual("Alerte levée", Urgence.libelleStatut("levee"))
        XCTAssertTrue(Urgence.simulee.contains("Aucune notification"))
    }

    func testUnExerciceNeSeConfondPasAvecUneVraieAlerte() {
        func a(exercice: Bool = false, suiteDe: String? = nil, simulee: Bool = false) -> AlerteUrgence {
            AlerteUrgence(
                id: "u1", modele: "confinement", exercice: exercice, texte: "t", statut: "en_cours", suiteDe: suiteDe, declencheLe: nil, closLe: nil,
                audience: AudienceUrgence(personnels: 1, familles: 0, exclus: 0, nonJoignables: 0), remiseSimulee: simulee)
        }
        XCTAssertEqual("EXERCICE", Urgence.badgeEnvoi(true))
        XCTAssertEqual("VRAIE ALERTE", Urgence.badgeEnvoi(false))
        XCTAssertEqual("Lancer l'exercice", Urgence.boutonConfirmer(true))
        XCTAssertEqual("Envoyer une vraie alerte", Urgence.boutonConfirmer(false))
        XCTAssertEqual("Exercice terminé", Urgence.libelleStatut("levee", exercice: true))
        XCTAssertEqual("Exercice en cours", Urgence.libelleStatut("en_cours", exercice: true))
        XCTAssertEqual("L'alerte est déclenchée.", Urgence.messageApresEnvoi(a()))
        XCTAssertEqual("L'exercice est lancé.", Urgence.messageApresEnvoi(a(exercice: true)))
        XCTAssertEqual("Le message est enregistré.", Urgence.messageApresEnvoi(a(suiteDe: "u0")))
        XCTAssertTrue(Urgence.messageApresEnvoi(a(simulee: true)).contains("aucun SMS"))
        XCTAssertEqual("Point de situation", Urgence.titreSuite(Urgence.modelePoint))
    }

    func testAlertesRecuesAConfirmerDAbord() {
        func r(_ id: String, accuse: String? = nil, statut: String = "en_cours", le: String) -> AlerteRecue {
            AlerteRecue(urgenceId: id, modele: "confinement", exercice: false, texte: "t", statut: statut, declencheLe: le, accuseLe: accuse)
        }
        let l = [
            r("vieille", accuse: "2026-12-26T10:01:00Z", le: "2026-12-26T10:00:00Z"),
            r("neuve", le: "2026-12-26T12:00:00Z"),
            r("close", statut: "levee", le: "2026-12-26T13:00:00Z"),
        ]
        XCTAssertEqual(["neuve", "close", "vieille"], Urgence.trierRecues(l).map(\.urgenceId))
        XCTAssertEqual(1, Urgence.aConfirmer(l))
        // L'accueil n'affiche que les alertes en cours, celle à confirmer d'abord ; une alerte levée n'y a pas sa place.
        XCTAssertEqual(["neuve", "vieille"], Urgence.enCours(l).map(\.urgenceId))
    }

    func testLeModuleSeMontreSelonLesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "notifications.urgence.declencher", portee: "etablissement")]).contient(.urgence))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "notifications.avis_voir", portee: "etablissement")]).contient(.urgence))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.urgence))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("urgence", cas: [
            "modeles": { _ = try await $0.urgenceModeles() },
            "alertes": { _ = try await $0.urgenceAlertes() },
            "apercu": { _ = try await $0.urgencePreparer(modele: "confinement", exercice: true) },
            "declencher": { _ = try await $0.urgenceDeclencher("p1", cle: "k") },
            "suivi": { _ = try await $0.urgenceSuivi("u1") },
            "mes_alertes": { _ = try await $0.mesAlertesUrgence() },
            "confirmer": { try await $0.urgenceConfirmer("u1", preuve: "p") },
        ])
    }
}
