import XCTest
@testable import ScolIACore

/// « Sorties : autorisations » (socle 42, famille) : miroir de `SortiesAutorisationTest.kt`.
final class SortiesAutorisationTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func eng(decision: String? = nil, signable: Bool = true) -> EngagementSortie {
        EngagementSortie(sortieId: "s1", participantId: "p1", titre: "Musée", debut: "2026-10-15T07:30:00Z", fin: "2026-10-15T15:00:00Z",
                         pointRendezVous: "Cour", enfantPrenom: "Léa", decision: decision, signable: signable)
    }

    func testListeLectureSignatureEtOpposition() async throws {
        let s = FauxServeur([
            "GET /voyages-engagements": (200, #"[{"sortie_id":"s2","participant_id":"p2","titre":"Théâtre","debut":"2026-11-20T08:00:00Z","fin":"2026-11-20T16:00:00Z","point_rendez_vous":null,"enfant_prenom":"Léa","decision":"accepte","signable":false},{"sortie_id":"s1","participant_id":"p 1","titre":"Musée","debut":"2026-10-15T07:30:00Z","fin":"2026-10-15T15:00:00Z","point_rendez_vous":"Cour du collège","enfant_prenom":"Adam","decision":null,"signable":true},{"sortie_id":"s3","participant_id":"p3","titre":"Cinéma","debut":"2026-09-30T08:00:00Z","fin":"2026-09-30T12:00:00Z","enfant_prenom":"Léa","decision":null,"signable":false}]"#),
            "GET /voyages/s1/engagement/p%201": (200, #"{"sortie_id":"s1","participant_id":"p 1","titre":"Musée","debut":"2026-10-15T07:30:00Z","fin":"2026-10-15T15:00:00Z","enfant_prenom":"Adam","decision":null,"signable":true}"#),
            "POST /voyages/s1/engagement/p%201/signer": (200, #"{"etat":"remplie"}"#),
            "POST /voyages/s1/engagement/p%201/opposition": (204, ""),
        ])
        let c = client(s)
        let l = SortiesAutorisation.ordonner(try await c.engagementsSorties())
        // À signer d'abord ; puis, parmi les autres, par date de départ.
        XCTAssertEqual(l.map(\.sortieId), ["s1", "s3", "s2"])
        XCTAssertEqual(SortiesAutorisation.nombreASigner(l), 1)
        XCTAssertEqual(SortiesAutorisation.libelleDecision(l[0]), "À signer")
        XCTAssertEqual(SortiesAutorisation.libelleDecision(l[1]), "En attente de l'établissement")
        XCTAssertEqual(SortiesAutorisation.libelleDecision(l[2]), "Accepté")
        XCTAssertEqual(SortiesAutorisation.titre(l[0]), "Musée — Adam")
        XCTAssertEqual(SortiesAutorisation.lignes(l[0]), ["15/10/2026 de 09:30 à 17:00", "Rendez-vous : Cour du collège"])
        let lu = try await c.lireEngagementSortie(l[0])
        XCTAssertEqual(lu.sortieId, "s1")
        let etat = try await c.signerEngagementSortie(l[0], decision: SortiesAutorisation.accepter, cle: "k1")
        XCTAssertEqual(etat.etat, "remplie")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains(#""decision":"accepte""#), corps)
        try await c.opposerEngagementSortie(l[0], cle: "k2")
        XCTAssertEqual(s.recues.last?.methode, "POST")
        XCTAssertTrue(s.recues.last?.url.absoluteString.hasSuffix("/voyages/s1/engagement/p%201/opposition") ?? false)
        XCTAssertEqual(SortiesAutorisation.intention("accepte", l[0]), "sortie-autorisation-accepte:s1:p 1")
    }

    func testEtatsEtTextesDeConfirmation() {
        let e = eng()
        XCTAssertTrue(SortiesAutorisation.aSigner(e))
        XCTAssertFalse(SortiesAutorisation.aSigner(eng(decision: "refuse")))
        XCTAssertFalse(SortiesAutorisation.aSigner(eng(signable: false)))
        XCTAssertEqual(SortiesAutorisation.libelleDecision(eng(decision: "refuse", signable: false)), "Refusé")
        XCTAssertTrue(SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.accepter).hasPrefix("Vous autorisez Léa à participer à « Musée »"))
        XCTAssertTrue(SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.refuser).hasPrefix("Vous refusez Léa"))
        XCTAssertEqual(SortiesAutorisation.messageSucces("accepte"), SortiesAutorisation.accepte)
        XCTAssertEqual(SortiesAutorisation.messageSucces("refuse"), SortiesAutorisation.refuse)
        XCTAssertFalse(SortiesAutorisation.noteOpposition.contains("a refusé"))
    }

    func testLePrixAfficheAccompagneLAccord() async throws {
        let s = FauxServeur(["POST /voyages/s1/engagement/p1/signer": (200, #"{"etat":"remplie"}"#)])
        let e = EngagementSortie(sortieId: "s1", participantId: "p1", titre: "Musée", debut: "2026-10-15T07:30:00Z", fin: "2026-10-15T15:00:00Z",
                                 pointRendezVous: "Cour", enfantPrenom: "Léa", signable: true,
                                 destinationLibelle: "Paris", prixCentimes: 12_000, paiementModalites: "En trois fois")
        XCTAssertEqual(SortiesAutorisation.prix(e), "Participation : \(FacturesFamille.euros(12_000)) par élève")
        XCTAssertEqual(SortiesAutorisation.lignes(e).count, 5)
        XCTAssertTrue(SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.accepter).contains("Participation"))
        XCTAssertFalse(SortiesAutorisation.questionSignature(e, decision: SortiesAutorisation.refuser).contains("Participation"))
        _ = try await client(s).signerEngagementSortie(e, decision: SortiesAutorisation.accepter)
        let accord = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(accord.contains(#""prix_centimes":12000"#), accord)
        _ = try await client(s).signerEngagementSortie(e, decision: SortiesAutorisation.refuser)
        let refus = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertFalse(refus.contains("prix_centimes"), refus)
        XCTAssertEqual(SortiesAutorisation.intention("accepte", e), "sortie-autorisation-accepte:s1:p1:12000")
        XCTAssertEqual(SortiesAutorisation.intention("refuse", e), "sortie-autorisation-refuse:s1:p1")
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.sortiesAutorisation))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.sortiesAutorisation))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.sortiesAutorisation))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let e = eng()
        try await ContratModule.verifier("sorties_autorisation", cas: [
            "liste": { _ = try await $0.engagementsSorties() },
            "lire": { _ = try await $0.lireEngagementSortie(e) },
            "signer": { _ = try await $0.signerEngagementSortie(e, decision: SortiesAutorisation.accepter) },
            "opposition": { try await $0.opposerEngagementSortie(e) },
        ])
    }
}
