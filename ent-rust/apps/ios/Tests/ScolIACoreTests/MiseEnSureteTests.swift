import XCTest
@testable import ScolIACore

/// Accueil et sûreté (socle 14, AC4a) : alerte de mise en sûreté, miroir de `MiseEnSureteTest.kt`.
final class MiseEnSureteTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let alerte = #"{"id":"a1","kind":"incendie","exercice":false,"declenchee_le":"2027-03-08T09:00:00Z","levee_le":null}"#

    func testModulePourQuiALeDroitDAlerteSurLEtablissement() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "accueil.alerte", portee: "etablissement")]).contient(.miseEnSurete))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "accueil.alerte", portee: "mes_classes")]).contient(.miseEnSurete))
        XCTAssertFalse(Capacites.espace(me: me("accueil"), droits: [Droit(action: "accueil.visiteurs", portee: "etablissement")]).contient(.miseEnSurete))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.miseEnSurete))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.miseEnSurete))
    }

    func testReelleEtExerciceNeSeConfondentPas() {
        let reelle = DeclencherAlerteBody(kind: "incendie", exercice: false)
        let exo = DeclencherAlerteBody(kind: "incendie", exercice: true)
        XCTAssertTrue(MiseEnSurete.questionDeclencher(reelle).contains("alerte réelle"))
        XCTAssertTrue(MiseEnSurete.questionDeclencher(exo).contains("exercice"))
        XCTAssertTrue(MiseEnSurete.avertissementDeclencher(reelle).contains("ne prévient personne"))
        XCTAssertTrue(MiseEnSurete.avertissementDeclencher(exo).contains("Personne n'est prévenu"))
        XCTAssertEqual(MiseEnSurete.titre(AlerteSurete(id: "a", kind: "incendie", exercice: false, declencheeLe: "x")), "Alerte réelle : incendie")
        XCTAssertEqual(MiseEnSurete.titre(AlerteSurete(id: "a", kind: "evacuation", exercice: true, declencheeLe: "x")), "Exercice : évacuation")
        XCTAssertNotEqual(MiseEnSurete.intentionDeclencher(reelle), MiseEnSurete.intentionDeclencher(exo))
    }

    func testPasDAlerteOuverteSeLitCommeNil() async throws {
        let s = FauxServeur(["GET /accueil/alerte": (200, "null")])
        let a = try await client(s).alerteOuverte()
        XCTAssertNil(a)
        let s2 = FauxServeur(["GET /accueil/alerte": (200, alerte)])
        let b = try await client(s2).alerteOuverte()
        XCTAssertEqual(b?.id, "a1")
    }

    func testDeclencherEnvoieLeCorpsEtLaCle() async throws {
        let s = FauxServeur(["POST /accueil/alerte": (201, alerte)])
        _ = try await client(s).declencherAlerte(DeclencherAlerteBody(kind: "incendie", exercice: true), cle: "k1")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(j["kind"] as? String, "incendie")
        XCTAssertEqual(j["exercice"] as? Bool, true)
    }

    func testPointerEnvoieLEleveEtLeStatutSansLireDeCorps() async throws {
        let s = FauxServeur(["POST /accueil/alerte/pointages": (201, "")])
        try await client(s).pointerAlerte(PointageAlerteBody(eleveId: "e1", statut: "manquant"), cle: "k2")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues.first?.corps)) as? [String: Any])
        XCTAssertEqual(j["eleve_id"] as? String, "e1")
        XCTAssertEqual(j["statut"] as? String, "manquant")
    }

    func testLaConfirmationApresDeclenchement() async throws {
        let s = FauxServeur(["POST /accueil/alerte/a1/confirmer": (204, "")])
        try await client(s).confirmerAlerte("a1", preuve: "preuve-passkey:abc")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: try XCTUnwrap(s.recues.first?.corps)) as? [String: String])
        XCTAssertEqual(j, ["confirmation": "preuve-passkey:abc"])
    }

    func testResumeEtNoms() {
        let p = PresentsAlerte(produiteLe: "t", alerte: AlerteSurete(id: "a", kind: "incendie", exercice: false, declencheeLe: "x"), elevesEnClasse: 212, internes: 18, visiteurs: 1, enSecurite: 150, aChercher: ["aaaaaaaa-bbbb", "c"])
        XCTAssertEqual(MiseEnSurete.resume(p), "212 élèves en classe, 18 internes, 1 visiteur · 150 pointés en sécurité · 2 à chercher")
        XCTAssertEqual(MiseEnSurete.nomOuReference("aaaaaaaa-bbbb", nil), "Élève (réf. aaaaaaaa)")
        XCTAssertEqual(MiseEnSurete.nomOuReference("x", "Léa Martin"), "Léa Martin")
        XCTAssertEqual(MiseEnSurete.heure("2027-03-08T08:05:00Z", fuseau: TimeZone(identifier: "Europe/Paris")!), "09:05")
    }

    func testHeureAvecFractionsEtChampExerciceObligatoire() async throws {
        XCTAssertEqual(MiseEnSurete.heure("2027-03-08T08:00:00.123456Z", fuseau: TimeZone(identifier: "Europe/Paris")!), "09:00")
        let s = FauxServeur(["GET /accueil/alerte": (200, #"{"id":"a1","kind":"incendie","declenchee_le":"2027-03-08T09:00:00Z"}"#)])
        do {
            _ = try await client(s).alerteOuverte()
            XCTFail("un champ exercice absent ne se lit jamais « alerte réelle »")
        } catch {}
    }

    func testListeVideNeRassureQueSiLAppelEstFait() {
        let a = AlerteSurete(id: "a", kind: "incendie", exercice: false, declencheeLe: "x")
        XCTAssertTrue(MiseEnSurete.messageListeVide(PresentsAlerte(produiteLe: "t", alerte: a, elevesEnClasse: 200, internes: 0, visiteurs: 0, enSecurite: 200, aChercher: [])).hasPrefix("Personne à chercher"))
        XCTAssertTrue(MiseEnSurete.messageListeVide(PresentsAlerte(produiteLe: "t", alerte: a, elevesEnClasse: 0, internes: 0, visiteurs: 2, enSecurite: 0, aChercher: [])).hasPrefix("Aucun élève compté"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("mise_en_surete", cas: [
            "alerte_ouverte": { _ = try await $0.alerteOuverte() },
            "declencher": { _ = try await $0.declencherAlerte(DeclencherAlerteBody(kind: "confinement", exercice: true)) },
            "lever": { _ = try await $0.leverAlerte("00000000-0000-4000-8000-000000000001") },
            "presents": { _ = try await $0.presentsAlerte() },
            "confirmer": { try await $0.confirmerAlerte("00000000-0000-4000-8000-000000000001", preuve: "p") },
        ])
    }
}
