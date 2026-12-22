import XCTest
@testable import ScolIACore

/// Voyages : fiche d'appel et appels d'étape hors ligne (socle 42, VOY-203), miroir de `AppelsVoyageTest.kt`.
final class AppelsVoyageTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func journal() -> JournalAppelsVoyage {
        let compteur = CompteurAppelsVoyage()
        return JournalAppelsVoyage(identifiant: { "cle-\(compteur.suivant())" }, maintenant: { "2026-12-20T10:00:00Z" })
    }

    let fiche = FicheAppelVoyage(
        sortieId: "s1", titre: "Londres", etat: "en_cours", debut: "2026-12-18T06:00:00Z", fin: "2026-12-21T18:00:00Z",
        etapes: [EtapeFiche(id: "e2", ordre: 2, type: "visite"), EtapeFiche(id: "e1", ordre: 3, type: "transport", appelRequis: true)],
        participants: [ParticipantFiche(participantId: "p1", nom: "Durand", prenom: "Léa"), ParticipantFiche(participantId: "p2", nom: "Martin", prenom: "Tom")])

    func testAppelNoteEnAttentePuisRetireApresReponse() {
        var j = journal()
        let a = j.noter(sortieId: "s1", etapeId: "e1", presents: ["p1", "p1"])
        XCTAssertEqual(a.presents, ["p1"])
        XCTAssertEqual(j.nbEnAttente(), 1)
        let b = j.appliquerReponse(sortieId: "s1", [ResultatAppelEtape(cleClient: a.cleClient, accepte: true, absentsIds: ["p2"], differe: true)])
        XCTAssertEqual(j.nbEnAttente(), 0)
        XCTAssertEqual(b.envoyes, 1)
        XCTAssertEqual(b.differes, 1)
        XCTAssertEqual(b.absentsIds, ["p2"])
    }

    func testUneCoupureGardeLesAppelsEtUnRefusEstRapporte() {
        var j = journal()
        let a1 = j.noter(sortieId: "s1", etapeId: "e1", presents: ["p1"])
        let a2 = j.noter(sortieId: "s1", etapeId: "e9", presents: ["p1"])
        let b = j.appliquerReponse(sortieId: "s1", [ResultatAppelEtape(cleClient: a2.cleClient, accepte: false, erreur: "etape_inconnue")])
        XCTAssertEqual(j.enAttente("s1"), [a1])
        XCTAssertEqual(b.envoyes, 0)
        XCTAssertEqual(b.refuses, ["étape inconnue"])
        XCTAssertTrue(AppelsVoyage.libelleBilan(b).contains("refusé : étape inconnue"))
    }

    func testLotBorneEtOrdreDeSaisie() throws {
        var j = journal()
        for _ in 0..<60 { j.noter(sortieId: "s1", etapeId: "e1", presents: []) }
        let lot = try XCTUnwrap(j.lot("s1"))
        XCTAssertEqual(lot.count, AppelsVoyage.lotMax)
        XCTAssertEqual(lot.first?.cleClient, "cle-1")
        XCTAssertNil(j.lot("autre"))
    }

    func testUnRefusResteGardeSeRefaitOuSAbandonne() throws {
        var j = journal()
        let a = j.noter(sortieId: "s1", etapeId: "e1", presents: ["p1", "p2"])
        _ = j.appliquerReponse(sortieId: "s1", [ResultatAppelEtape(cleClient: a.cleClient, accepte: false, erreur: "participant_inconnu")])
        XCTAssertEqual(j.refuses("s1").count, 1)
        XCTAssertEqual(j.nbEnAttente(), 0)
        XCTAssertFalse(j.estVide())
        XCTAssertNil(j.lot("s1"))
        var k = journal()
        try k.importer(try j.exporter())
        XCTAssertEqual(j.refuses("s1"), k.refuses("s1"))
        j.refaire(sortieId: "s1", cleClient: a.cleClient, attendus: ["p1"])
        XCTAssertEqual(j.lot("s1")?.first?.presents, ["p1"])
        XCTAssertEqual(j.lot("s1")?.first?.faitLe, a.faitLe)
        j.abandonner(sortieId: "s1", cleClient: a.cleClient)
        XCTAssertTrue(j.estVide())
    }

    @MainActor
    func testEnvoiDeToutLeJournalGardeToutSurErreur() async {
        var j = journal()
        j.noter(sortieId: "s1", etapeId: "e1", presents: ["p1"])
        j.noter(sortieId: "s2", etapeId: "e2", presents: ["p1"])
        // La première sortie est refusée en bloc : la seconde part quand même.
        let e = await envoyerAppelsEnAttente(
            journal: { j },
            appliquer: { s, r in j.appliquerReponse(sortieId: s, r) },
            envoyer: { s, lot in
                if s == "s1" { throw ErreurApi.format }
                return lot.map { ResultatAppelEtape(cleClient: $0.cleClient, accepte: true) }
            })
        XCTAssertNotNil(e.erreur)
        XCTAssertEqual(e.bilans["s2"]?.envoyes, 1)
        XCTAssertEqual(j.nbEnAttente(), 1)
        let coupure = await envoyerAppelsEnAttente(
            journal: { j },
            appliquer: { s, r in j.appliquerReponse(sortieId: s, r) },
            envoyer: { _, _ in throw ErreurApi.horsLigne })
        XCTAssertTrue(coupure.coupure)
        XCTAssertEqual(j.nbEnAttente(), 1)
    }

    func testExportImportEtEffacement() throws {
        var j = journal()
        j.noter(sortieId: "s1", etapeId: "e1", presents: ["p1"])
        var k = journal()
        try k.importer(try j.exporter())
        XCTAssertEqual(j.enAttente("s1"), k.enAttente("s1"))
        k.toutEffacer()
        XCTAssertEqual(k.nbEnAttente(), 0)
    }

    func testFicheGardeeJusquAuLendemainDeLaFinMaisPas14JoursAuDela() {
        let f = ISO8601DateFormatter()
        let maintenant = f.date(from: "2026-12-19T08:00:00Z")!
        let e = AppelsVoyage.entreeFiche(fiche, brut: Data("{}".utf8), maintenant: maintenant)
        XCTAssertFalse(e.echue(maintenant.addingTimeInterval(2 * 86_400)))
        XCTAssertTrue(e.echue(f.date(from: "2026-12-23T00:00:00Z")!))
        let longue = FicheAppelVoyage(sortieId: "s1", titre: "Long", fin: "2027-06-01T00:00:00Z")
        let l = AppelsVoyage.entreeFiche(longue, brut: Data("{}".utf8), maintenant: maintenant)
        XCTAssertTrue(l.echue(maintenant.addingTimeInterval(15 * 86_400)))
        XCTAssertFalse(l.echue(maintenant.addingTimeInterval(13 * 86_400)))
    }

    func testUneEntreeSansPlafondGardeLes24Heures() throws {
        let sans = #"{"json":"e30=","horodatage":0,"expire":9999999999}"#
        let e = try JSONDecoder().decode(EntreeCache.self, from: Data(sans.utf8))
        XCTAssertEqual(e.plafond, DureeCache.max)
    }

    func testAbsentsConfirmationEtOrdreDesEtapes() {
        XCTAssertEqual(AppelsVoyage.absents(fiche, presents: ["p1"]).map(\.prenom), ["Tom"])
        XCTAssertNil(AppelsVoyage.confirmation(nbAbsents: 0))
        XCTAssertTrue(AppelsVoyage.confirmation(nbAbsents: 2)!.hasPrefix("2 élèves"))
        XCTAssertEqual(AppelsVoyage.etapesTriees(fiche).map(\.id), ["e1", "e2"])
    }

    func testIndexAllerRetourEtTolerantAuxDonneesIllisibles() {
        let l = [(id: "s1", titre: "Londres"), (id: "s2", titre: "Rome")]
        let d = AppelsVoyage.decoderIndex(AppelsVoyage.encoderIndex(l))
        XCTAssertEqual(d.map(\.id), ["s1", "s2"])
        XCTAssertTrue(AppelsVoyage.decoderIndex(Data("pas du json".utf8)).isEmpty)
    }

    func testLaFicheDecodeEtLEnvoiPorteLaCleDuPremierAppel() async throws {
        let s = FauxServeur([
            "GET /voyages/s1/appel/fiche": (200, """
            {"sortie_id":"s1","titre":"Londres","etat":"en_cours","debut":"2026-12-18T06:00:00Z","fin":"2026-12-21T18:00:00Z",
             "point_rendez_vous":null,"consignes_transport":null,
             "etapes":[{"id":"e1","ordre":1,"type":"transport","debut":"2026-12-18T06:00:00Z","fin":null,"lieu":null,"appel_requis":true}],
             "participants":[{"participant_id":"p1","nom":"Durand","prenom":"Léa","contacts":[{"nom":"Durand","prenom":"Anne","relation":"mère","telephone":"+33600000000","telephone_2":null}]}],
             "adultes":[{"nom":"Petit","prenom":null,"role":"responsable","telephone":null}],"generee_le":"2026-12-19T08:00:00Z","champ_futur":1}
            """),
            "POST /voyages/s1/appels-etape": (200, #"[{"cle_client":"cle-1","accepte":true,"deja":false,"erreur":null,"attendus":1,"presents":0,"absents":1,"absents_ids":["p1"],"differe":true}]"#),
        ])
        let c = client(s)
        let (f, brut) = try await c.ficheAppelVoyage("s1")
        XCTAssertEqual(f.participants[0].contacts[0].telephone2, nil)
        XCTAssertEqual(f.participants[0].contacts[0].telephone, "+33600000000")
        XCTAssertTrue(f.etapes[0].appelRequis)
        XCTAssertFalse(brut.isEmpty)
        var j = journal()
        j.noter(sortieId: "s1", etapeId: "e1", presents: [])
        let lot = try XCTUnwrap(j.lot("s1"))
        let r = try await c.envoyerAppelsEtape("s1", lot)
        XCTAssertEqual(s.recues[1].entetes["Idempotency-Key"], "cle-neuve")
        let corps = try JSONSerialization.jsonObject(with: s.recues[1].corps!) as! [[String: Any]]
        XCTAssertEqual(corps[0]["etape_id"] as? String, "e1")
        XCTAssertEqual(corps[0]["fait_le"] as? String, "2026-12-20T10:00:00Z")
        XCTAssertEqual(r[0].absentsIds, ["p1"])
    }
}

final class CompteurAppelsVoyage: @unchecked Sendable {
    private var n = 0
    private let verrou = NSLock()
    func suivant() -> Int { verrou.lock(); defer { verrou.unlock() }; n += 1; return n }
}
