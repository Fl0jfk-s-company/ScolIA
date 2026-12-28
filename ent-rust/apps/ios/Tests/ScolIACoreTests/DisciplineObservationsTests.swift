import XCTest
@testable import ScolIACore

/// Observations de défense déposées depuis le mobile, miroir de `DisciplineObservationsTest.kt`.
final class DisciplineObservationsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let procedure = ProcedureFamille(
        id: "d1", numero: "D-7", etat: "Information envoyée", finDelaiDefense: "2027-03-21", peutDeposer: true,
        mesObservations: [ObservationDeposee(id: "o1", nature: "ecrite", texte: " Nous contestons. ", creeLe: "2027-03-10T18:45:00Z")]
    )

    func testCorpsValideSelonLeGeste() {
        XCTAssertNil(DisciplineFamille.depotObservations("ecrite", "   "))
        XCTAssertNil(DisciplineFamille.depotObservations("orale", "Texte"))
        XCTAssertNil(DisciplineFamille.depotObservations("ecrite", String(repeating: "a", count: DisciplineFamille.maxObservations + 1)))
        XCTAssertNil(DisciplineFamille.depotObservations("rendez_vous_demande", String(repeating: "a", count: DisciplineFamille.maxRendezVous + 1)))
        XCTAssertEqual(DisciplineFamille.depotObservations("ecrite", "  Texte "), DepotObservationsBody(nature: "ecrite", texte: "Texte"))
        XCTAssertEqual(DisciplineFamille.depotObservations("rendez_vous_demande", "Merci de nous recevoir"), DepotObservationsBody(nature: "rendez_vous_demande", texte: "Merci de nous recevoir"))
        XCTAssertEqual(DisciplineFamille.naturesDepot.count, 2)
    }

    func testDelaiEtLignesAffiches() {
        XCTAssertEqual(DisciplineFamille.delaiDefense(procedure), "Vous pouvez déposer vos observations jusqu'au 21/03/2027. L'établissement vérifie le délai au moment de l'envoi.")
        XCTAssertNil(DisciplineFamille.delaiDefense(ProcedureFamille(id: "d2", etat: "Classée")))
        XCTAssertEqual(DisciplineFamille.ligneObservation(procedure.mesObservations[0]), "Déposé le 10/03/2027 à 19:45 · Mes observations écrites : Nous contestons.")
        XCTAssertEqual(DisciplineFamille.infoDepot(procedure.mesObservations[0]), "Votre message est déposé au dossier le 10/03/2027 à 19:45.")
        XCTAssertEqual(DisciplineFamille.infoDepot(ObservationDeposee(id: "o2", nature: "ecrite")), "Votre message est déposé au dossier.")
        XCTAssertFalse(DisciplineFamille.mentionWeb.contains("observations"))
    }

    func testDepotEnvoyeAvecCleDIntention() async throws {
        let s = FauxServeur(["POST /discipline/procedures/d1/observations": (201, #"{"id":"o9","nature":"ecrite","par_la_famille":true,"texte":"Nous contestons.","tenue_le":"2027-03-10T18:45:00Z","cree_le":"2027-03-10T18:45:00Z"}"#)])
        let b = try XCTUnwrap(DisciplineFamille.depotObservations("ecrite", "Nous contestons."))
        let o = try await client(s).deposerObservations("d1", b, cle: "k1")
        XCTAssertEqual(o.id, "o9")
        XCTAssertEqual(s.recues.first?.entetes["Idempotency-Key"], "k1")
        XCTAssertTrue(String(data: s.recues.first?.corps ?? Data(), encoding: .utf8)?.contains("\"nature\":\"ecrite\"") ?? false)
        XCTAssertNotEqual(DisciplineFamille.intentionDeposer("d1", b), DisciplineFamille.intentionDeposer("d2", b))
    }

    func testRefusDuServeurRemonte() async throws {
        let s = FauxServeur(["POST /discipline/procedures/d1/observations": (403, "Le délai de défense est écoulé.")])
        let b = try XCTUnwrap(DisciplineFamille.depotObservations("ecrite", "Trop tard"))
        do {
            _ = try await client(s).deposerObservations("d1", b, cle: "k1")
            XCTFail("le refus du serveur doit remonter")
        } catch ErreurApi.interdit {
        } catch {
            XCTFail("erreur inattendue : \(error)")
        }
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("discipline_famille", cas: [
            "procedures": {
                let l = try await $0.proceduresFamille("00000000-0000-0000-0000-000000000003")
                XCTAssertEqual(l.count, 2)
                XCTAssertTrue(l[0].peutDeposer)
                XCTAssertEqual(l[0].mesObservations.map(\.nature), ["ecrite"])
                XCTAssertFalse(l[1].peutDeposer)
            },
            "observations": { _ = try await $0.deposerObservations("00000000-0000-0000-0000-000000000030", DepotObservationsBody(nature: "ecrite", texte: "Texte")) },
        ])
    }
}
