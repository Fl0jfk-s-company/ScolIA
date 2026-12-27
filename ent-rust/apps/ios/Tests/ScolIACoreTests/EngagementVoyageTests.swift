import XCTest
@testable import ScolIACore

/// « Autorisation de voyage » (famille) : miroir de `EngagementVoyageTest.kt`.
final class EngagementVoyageTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let liste = #"[{"sortie_id":"s2","participant_id":"p2","titre":"Musée","debut":"2026-11-10T08:00:00Z","fin":"2026-11-10T17:00:00Z","point_rendez_vous":null,"enfant_prenom":"Tom","decision":"accepte","signable":false},{"sortie_id":"s1","participant_id":"p1","titre":"Voyage à Rome","debut":"2027-02-28T23:00:00Z","fin":"2027-03-06T20:00:00Z","point_rendez_vous":"Parking du lycée","enfant_prenom":"Léa","decision":null,"signable":true}]"#

    func testLectureTriEtPhrases() async throws {
        let s = FauxServeur(["GET /voyages-engagements": (200, liste)])
        let l = EngagementVoyageEcran.trier(try await client(s).engagementsVoyage())
        XCTAssertEqual(l.map(\.sortieId), ["s1", "s2"])
        XCTAssertEqual(EngagementVoyageEcran.periode(l[0]), "du 01/03/2027 au 06/03/2027")
        XCTAssertEqual(EngagementVoyageEcran.periode(l[1]), "le 10/11/2026")
        XCTAssertEqual(EngagementVoyageEcran.titre(l[0]), "Voyage à Rome · Léa")
        XCTAssertEqual(EngagementVoyageEcran.libelleDecision(l[0].decision), "En attente de votre réponse")
        XCTAssertEqual(EngagementVoyageEcran.libelleDecision(l[1].decision), "Autorisation donnée")
        XCTAssertEqual(EngagementVoyageEcran.libelleDecision("refuse"), "Participation refusée")
    }

    func testSigner() async throws {
        let s = FauxServeur(["POST /voyages/s1/engagement/p1/signer": (200, #"{"etat":"accepte"}"#)])
        let e = EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "Voyage à Rome", debut: "2027-03-01T06:00:00Z", fin: "2027-03-06T20:00:00Z", enfantPrenom: "Léa", signable: true)
        let r = try await client(s).signerEngagementVoyage(e, decision: "accepte", cle: "k1")
        XCTAssertEqual(r.etat, "accepte")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"decision":"accepte"}"#)
        XCTAssertEqual(EngagementVoyageEcran.intention(e, "accepte"), "engagement-voyage:s1:p1:accepte")
        XCTAssertTrue(EngagementVoyageEcran.intention(e, "refuse").hasPrefix(EngagementVoyageEcran.famille(e)))
        XCTAssertEqual(EngagementVoyageEcran.phrase("accepte"), "Autorisation donnée.")
        XCTAssertEqual(EngagementVoyageEcran.phrase("refuse"), "Participation refusée.")
    }

    func testAccepterUneSortieAPrixRenvoieLePrixAfficheEtRefuserNon() async throws {
        let s = FauxServeur(["POST /voyages/s1/engagement/p1/signer": (200, #"{"etat":"accepte"}"#)])
        let e = EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "Voyage à Rome", debut: "2027-03-01T06:00:00Z", fin: "2027-03-06T20:00:00Z", enfantPrenom: "Léa", signable: true, destinationLibelle: "Rome", paiementModalites: "3 fois", prixCentimes: 45000)
        _ = try await client(s).signerEngagementVoyage(e, decision: "accepte", cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"decision":"accepte","prix_centimes":45000}"#)
        _ = try await client(s).signerEngagementVoyage(e, decision: "refuse", cle: "k2")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"decision":"refuse"}"#)
        XCTAssertEqual(EngagementVoyageEcran.libellePrix(e), "Participation : 450,00 € par élève")
        XCTAssertEqual(EngagementVoyageEcran.intention(e, "accepte"), "engagement-voyage:s1:p1:accepte:45000")
        XCTAssertEqual(EngagementVoyageEcran.intention(e, "refuse"), "engagement-voyage:s1:p1:refuse")
        XCTAssertEqual(EngagementVoyageEcran.libellePaiement(e), "Paiement : 3 fois")
        XCTAssertEqual(EngagementVoyageEcran.resumeConfirmation(e), "Voyage à Rome · Léa, du 01/03/2027 au 06/03/2027. Participation : 450,00 € par élève")
    }

    func testSansPrixAnnonceRienNEstAffiche() {
        let e = EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "Sortie", debut: "2027-03-01T06:00:00Z", fin: "2027-03-01T16:00:00Z", enfantPrenom: "Léa", signable: true)
        XCTAssertNil(EngagementVoyageEcran.libellePrix(e))
        XCTAssertNil(EngagementVoyageEcran.libellePaiement(e))
        XCTAssertEqual(EngagementVoyageEcran.resumeConfirmation(e), "Sortie · Léa, le 01/03/2027.")
    }

    func testOppositionPourLeTitulaireSeulement() async throws {
        let s = FauxServeur(["POST /voyages/s1/engagement/p1/opposition": (204, "")])
        let e = EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "Sortie", debut: "2027-03-01T06:00:00Z", fin: "2027-03-01T16:00:00Z", enfantPrenom: "Léa", signable: true)
        try await client(s).opposerEngagementVoyage(e, cle: "k1")
        XCTAssertEqual(s.recues.last?.methode, "POST")
        XCTAssertTrue(EngagementVoyageEcran.peutOpposer(.famille, e))
        XCTAssertFalse(EngagementVoyageEcran.peutOpposer(.eleve, e))
        XCTAssertTrue(EngagementVoyageEcran.intentionOpposition(e).hasPrefix(EngagementVoyageEcran.famille(e)))
    }

    func testLeModuleSeMontreAuxFamillesEtAuxElevesPasAuPersonnel() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.engagementVoyage))
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.engagementVoyage))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.engagementVoyage))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("engagement_voyage", cas: [
            "liste": { _ = try await $0.engagementsVoyage() },
            "signer": { _ = try await $0.signerEngagementVoyage(EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "V", debut: "2027-03-01T06:00:00Z", fin: "2027-03-02T06:00:00Z", enfantPrenom: "Léa"), decision: "accepte") },
            "opposition": { try await $0.opposerEngagementVoyage(EngagementVoyage(sortieId: "s1", participantId: "p1", titre: "V", debut: "2027-03-01T06:00:00Z", fin: "2027-03-02T06:00:00Z", enfantPrenom: "Léa")) },
        ])
    }
}
