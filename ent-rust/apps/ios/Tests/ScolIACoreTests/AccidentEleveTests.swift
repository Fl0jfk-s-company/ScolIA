import XCTest
@testable import ScolIACore

/// « Déclarer un accident » (socle 34) : miroir de `AccidentEleveTest.kt`, sur les fixtures `contrat/mobile/accident_eleve/`.
final class AccidentEleveTests: XCTestCase {
    let midi = ISO8601DateFormatter().date(from: "2026-12-28T11:00:00Z")!

    func erreur(eleve: String? = "e", heure: String = "11:45", lieu: String = "Cour", circ: String = "Chute en courant") -> String? {
        AccidentEleve.erreur(eleveId: eleve, jour: "28/12/2026", heure: heure, lieu: lieu, circonstances: circ, temoins: "", complement: "", maintenant: midi)
    }

    func testHeureDeParisConvertieEnUtc() {
        XCTAssertEqual(AccidentEleve.instant("28/12/2026", "11:45"), "2026-12-28T10:45:00Z")
        XCTAssertEqual(AccidentEleve.instant("01/07/2026", "11:45"), "2026-07-01T09:45:00Z")
        XCTAssertEqual(AccidentEleve.jour(midi), "28/12/2026")
        XCTAssertEqual(AccidentEleve.heure(midi), "12:00")
        XCTAssertNil(AccidentEleve.instant("31/02/2026", "11:45"))
        XCTAssertNil(AccidentEleve.instant("28/12/2026", "25:00"))
    }

    func testSaisieBorneeCommeLeServeur() {
        XCTAssertNil(erreur())
        XCTAssertEqual(erreur(eleve: nil), "Choisissez l'élève.")
        XCTAssertEqual(erreur(heure: "12:30"), "La date de l'accident est dans le futur.")
        XCTAssertEqual(erreur(lieu: "a"), "Lieu : 2 à 120 caractères, sur une ligne.")
        XCTAssertEqual(erreur(circ: "abc"), "Circonstances : 5 à 2000 caractères.")
    }

    func testUneFicheDejaRecueNEstPasUneErreur() async throws {
        let corps = SaisieAccident(eleveId: "e", survenuLe: "2026-12-28T10:45:00Z", lieu: "Cour", circonstances: "Chute", soins: [], temoins: "", suite: "en_classe", complement: "")
        func client(_ statut: Int, _ texte: String) -> ApiClient {
            ApiClient(baseURL: FauxServeur.base, transport: FauxServeur(["POST /sante/accidents": (statut, texte)]), jeton: { "jeton" })
        }
        func refus(_ code: String) -> String { #"{"erreur":{"code":"\#(code)","message":"refus","champs":[]}}"# }
        let neuve = try await client(204, "").declarerAccident(corps, cle: "k")
        XCTAssertFalse(neuve)
        let deja = try await client(409, refus("idempotence.non_rejouable")).declarerAccident(corps, cle: "k")
        XCTAssertTrue(deja)
        do {
            try await client(409, refus("idempotence.en_cours")).declarerAccident(corps, cle: "k")
            XCTFail("un envoi en cours reste une erreur")
        } catch let e as ErreurApi {
            XCTAssertEqual(e.code, "idempotence.en_cours")
        }
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("accident_eleve", cas: [
            "eleves": { _ = try await $0.chercherEleves("Lina") },
            "declarer": { try await $0.declarerAccident(SaisieAccident(eleveId: "e", survenuLe: "2026-12-28T10:45:00Z", lieu: "Cour", circonstances: "Chute", soins: [], temoins: "", suite: "en_classe", complement: "")) },
        ])
    }
}
