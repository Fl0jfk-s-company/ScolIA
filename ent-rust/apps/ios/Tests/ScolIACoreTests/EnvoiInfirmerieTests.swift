import XCTest
@testable import ScolIACore

/// Santé (socle 34, S2) : envoyer un élève à l'infirmerie, miroir de `EnvoiInfirmerieTest.kt`.
final class EnvoiInfirmerieTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func e(_ id: String, _ statut: String, _ envoye: String = "2027-03-08T09:00:00Z") -> EnvoiSuivi {
        EnvoiSuivi(mouvementId: "m\(id)", eleveId: "e\(id)", eleveNom: "Léa Martin", envoyeLe: envoye, statut: statut)
    }

    func testModulePourQuiALeDroitDEnvoyer() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "sante.envoyer", portee: "mes_classes")]).contient(.envoiInfirmerie))
        XCTAssertTrue(Capacites.espace(me: me("vie_scolaire"), droits: [Droit(action: "sante.envoyer", portee: "etablissement")]).contient(.envoiInfirmerie))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.envoiInfirmerie))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.envoiInfirmerie))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.envoiInfirmerie))
    }

    func testLesEnvoisQuiDemandentAttentionPassentEnPremier() {
        let l = EnvoiInfirmerie.ordonner([e("1", "pris_en_charge"), e("2", "en_route"), e("3", "non_arrive"), e("4", "retour_en_classe", "2027-03-08T10:00:00Z")])
        XCTAssertEqual(l.map(\.mouvementId), ["m3", "m2", "m4", "m1"])
        XCTAssertEqual(EnvoiInfirmerie.libelleStatut("non_arrive"), "Non arrivé : prévenir la vie scolaire")
    }

    func testEnvoyerEnvoieLEleveEtLUrgenceSansMotifAvecUneCle() async throws {
        let rep = #"{"mouvement_id":"m1","eleve_id":"e1","eleve_nom":"Léa Martin","envoye_le":"2027-03-08T09:00:00.25Z","statut":"en_route","retour_le":null}"#
        let s = FauxServeur(["POST /sante/mouvements/envois": (201, rep)])
        _ = try await client(s).envoyerInfirmerie(EnvoiInfirmerieBody(eleveId: "e1", urgent: true), cle: "k1")
        let r = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k1")
        let corps = String(data: r.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains("\"eleve_id\":\"e1\"") && corps.contains("\"urgent\":true"))
        XCTAssertFalse(corps.contains("motif"))
    }

    func testHeureEtPhrases() {
        XCTAssertEqual(EnvoiInfirmerie.heure("2027-03-08T08:00:00.123Z", fuseau: TimeZone(identifier: "Europe/Paris")!), "09:00")
        XCTAssertTrue(EnvoiInfirmerie.question("Léa", urgent: true).contains("urgence"))
        XCTAssertNotEqual(EnvoiInfirmerie.intention(EnvoiInfirmerieBody(eleveId: "e", urgent: true)), EnvoiInfirmerie.intention(EnvoiInfirmerieBody(eleveId: "e", urgent: false)))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("envoi_infirmerie", cas: [
            "mes_envois": { _ = try await $0.mesEnvoisInfirmerie() },
            "envoyer": { _ = try await $0.envoyerInfirmerie(EnvoiInfirmerieBody(eleveId: "00000000-0000-0000-0000-000000000007", urgent: true)) },
        ])
    }
}
